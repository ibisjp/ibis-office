// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Side-by-side Markdown source & preview split view for Documents (`.md` / `.markdown`)
//! and Marp Presentations (K0282).
//!
//! Adapted from `sorane-dev/docs` (`sorane` branch, commits `83295f3ed1`..`47ae4ea236`,
//! author: masanork, CLA agreed 2026-11-13:
//! https://github.com/ibisjp/ibis-office/issues/157#issuecomment-6867933800).
//!
//! Provides:
//! - Pure-Rust zero-C syntax highlighter & section folder (`PureRustMarkdownHighlighter`,
//!   `markdown_highlighter_factory`) using `gpui_kit::component::input::Editor`.
//! - Unified per-tab [`MarkdownSplitState`] for both Document (DOCX) and Presentation (Marp)
//!   screens, with live source-to-preview sync, visual-to-source sync, Undo/Redo, dirty tracking,
//!   byte-exact Markdown saving, bidirectional scroll sync, and a draggable split divider.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{
    Editor, EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputEvent,
    InputHighlighter, InputHighlighterFactory, Redo as EditorRedo, Rope, RopeExt as _,
    Undo as EditorUndo,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_formats::Kind;

use crate::editor::BaseEditor;

pub const DEFAULT_SPLIT_RATIO: f32 = 0.38;
pub const MIN_SPLIT_RATIO: f32 = 0.20;
pub const MAX_SPLIT_RATIO: f32 = 0.80;

pub fn clamp_split_ratio(ratio: f32) -> f32 {
    if ratio.is_finite() {
        ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO)
    } else {
        DEFAULT_SPLIT_RATIO
    }
}

/// Active per-tab Markdown split view state (K0282).
pub struct MarkdownSplitState {
    pub editor: Entity<EditorState>,
    /// Current UTF-8 source text mirrored from `editor`.
    pub current_text: String,
    /// Exact UTF-8 source text at open or last save (used for dirty state & undo-to-clean, T17).
    pub clean_text: String,
    /// Left source pane width fraction in `MIN_SPLIT_RATIO..=MAX_SPLIT_RATIO`.
    pub split_ratio: f32,
    /// Active divider drag `(start_pointer_x, start_ratio)`.
    pub split_drag: Option<(f32, f32)>,
    /// Measured width of the split container in pixels.
    pub split_container_width: Rc<Cell<f32>>,
    /// Guard suppressing `InputEvent::Change` during programmatic visual -> source sync.
    pub suppress_source_event: bool,
    /// `Document::edit_serial()` last synchronized with `current_text`.
    pub last_doc_serial: u64,
    /// Last synced vertical scroll offset of the source pane (positive downward px).
    pub last_source_scroll_y: Cell<f32>,
    /// Last synced vertical scroll offset of the preview pane (positive downward px).
    pub last_preview_scroll_y: Cell<f32>,
    /// Suppresses 1 frame of source -> preview scroll echo after programmatic `set_scroll_offset`.
    pub syncing_source_scroll: Cell<bool>,
    /// Non-fatal parse error shown inline while preserving last valid preview.
    pub last_error: Option<SharedString>,
    pub _subscription: Subscription,
}

// ---------------------------------------------------------------------------
// Pure-Rust Markdown Syntax Highlighter & Folding (`InputHighlighter`)
// ---------------------------------------------------------------------------

struct LineSlice {
    idx: usize,
    start: usize,
    end: usize,
}

fn split_line_slices(text: &str) -> Vec<LineSlice> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut idx = 0usize;
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            let end = if i > start && text.as_bytes()[i - 1] == b'\r' { i - 1 } else { i };
            out.push(LineSlice { idx, start, end });
            start = i + 1;
            idx += 1;
        }
    }
    if start <= text.len() {
        let end = if text.len() > start && text.as_bytes()[text.len() - 1] == b'\r' {
            text.len() - 1
        } else {
            text.len()
        };
        out.push(LineSlice { idx, start, end });
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Heading,
    Strong,
    Emphasis,
    Strike,
    Code,
    CodeFence,
    Quote,
    ListMarker,
    LinkText,
    LinkUri,
    FrontmatterDelimiter,
    FrontmatterKey,
    TablePipe,
    HorizontalRule,
    HtmlComment,
    MathBlock,
}

impl TokenKind {
    fn resolve(self, resolver: &dyn HighlightStyleResolver) -> HighlightStyle {
        match self {
            TokenKind::Heading => resolver.style("title").unwrap_or_else(|| HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..HighlightStyle::default()
            }),
            TokenKind::Strong => resolver.style("emphasis.strong").unwrap_or_else(|| HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..HighlightStyle::default()
            }),
            TokenKind::Emphasis => resolver.style("emphasis").unwrap_or_else(|| HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..HighlightStyle::default()
            }),
            TokenKind::Strike => {
                let mut s = resolver.style("comment").unwrap_or_default();
                s.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.0),
                    color: s.color,
                });
                s
            }
            TokenKind::Code | TokenKind::MathBlock => resolver
                .style("text.literal")
                .or_else(|| resolver.style("string"))
                .unwrap_or_default(),
            TokenKind::CodeFence => resolver
                .style("keyword")
                .or_else(|| resolver.style("comment"))
                .unwrap_or_default(),
            TokenKind::Quote | TokenKind::HtmlComment => {
                resolver.style("comment").unwrap_or_default()
            }
            TokenKind::ListMarker => resolver
                .style("punctuation.list_marker")
                .or_else(|| resolver.style("keyword"))
                .unwrap_or_default(),
            TokenKind::LinkText => resolver
                .style("link_text")
                .or_else(|| resolver.style("string"))
                .unwrap_or_default(),
            TokenKind::LinkUri => resolver
                .style("link_uri")
                .or_else(|| resolver.style("comment"))
                .unwrap_or_default(),
            TokenKind::FrontmatterDelimiter | TokenKind::HorizontalRule => {
                resolver.style("keyword").or_else(|| resolver.style("comment")).unwrap_or_default()
            }
            TokenKind::FrontmatterKey => resolver
                .style("property")
                .or_else(|| resolver.style("keyword"))
                .unwrap_or_default(),
            TokenKind::TablePipe => resolver
                .style("punctuation")
                .or_else(|| resolver.style("comment"))
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    range: Range<usize>,
    kind: TokenKind,
}

/// Pure-Rust Markdown highlighter (zero C / tree-sitter dependencies) shared across
/// Documents and Marp Presentations.
pub struct PureRustMarkdownHighlighter {
    spans: Vec<Span>,
    folds: Vec<FoldRange>,
}

impl PureRustMarkdownHighlighter {
    pub fn new() -> Self {
        Self {
            spans: Vec::new(),
            folds: Vec::new(),
        }
    }

    pub fn reparse(&mut self, text: &str) {
        self.spans.clear();
        self.folds.clear();

        let line_starts = split_line_slices(text);
        let mut in_frontmatter = false;
        let mut frontmatter_start_line: Option<usize> = None;
        let mut in_fence: Option<(u8, usize, usize)> = None;
        let mut in_math: Option<usize> = None;
        let mut heading_stack: Vec<(usize, usize)> = Vec::new();

        for slice in &line_starts {
            let line_idx = slice.idx;
            let start = slice.start;
            let end = slice.end;
            let line = &text[start..end];
            let trimmed = line.trim_start();
            let leading = line.len() - trimmed.len();

            if line_idx == 0 && line.trim_start_matches('\u{feff}').trim() == "---" {
                in_frontmatter = true;
                frontmatter_start_line = Some(0);
                self.spans.push(Span {
                    range: start..end,
                    kind: TokenKind::FrontmatterDelimiter,
                });
                continue;
            }
            if in_frontmatter {
                let t = line.trim();
                if t == "---" || t == "..." {
                    self.spans.push(Span {
                        range: start..end,
                        kind: TokenKind::FrontmatterDelimiter,
                    });
                    if let Some(fm_start) = frontmatter_start_line.take()
                        && line_idx > fm_start
                    {
                        self.folds.push(FoldRange::new(fm_start, line_idx));
                    }
                    in_frontmatter = false;
                } else if let Some(colon) = line.find(':') {
                    self.spans.push(Span {
                        range: start..start + colon,
                        kind: TokenKind::FrontmatterKey,
                    });
                }
                continue;
            }

            if let Some((fch, flen, fstart)) = in_fence {
                let count = trimmed.bytes().take_while(|&b| b == fch).count();
                if count >= flen && trimmed[count..].trim().is_empty() {
                    self.spans.push(Span {
                        range: start..end,
                        kind: TokenKind::CodeFence,
                    });
                    if line_idx > fstart {
                        self.folds.push(FoldRange::new(fstart, line_idx));
                    }
                    in_fence = None;
                } else if start < end {
                    self.spans.push(Span {
                        range: start..end,
                        kind: TokenKind::Code,
                    });
                }
                continue;
            }

            if let Some(mstart) = in_math {
                if start < end {
                    self.spans.push(Span {
                        range: start..end,
                        kind: TokenKind::MathBlock,
                    });
                }
                if trimmed == "$$" {
                    if line_idx > mstart {
                        self.folds.push(FoldRange::new(mstart, line_idx));
                    }
                    in_math = None;
                }
                continue;
            }

            if leading <= 3 && trimmed.starts_with("$$") {
                self.spans.push(Span {
                    range: start..end,
                    kind: TokenKind::MathBlock,
                });
                let after = trimmed[2..].trim();
                if !(after.len() >= 2 && after.ends_with("$$")) {
                    in_math = Some(line_idx);
                }
                continue;
            }

            if leading <= 3 && (trimmed.starts_with("```") || trimmed.starts_with("~~~")) {
                let fch = trimmed.as_bytes()[0];
                let count = trimmed.bytes().take_while(|&b| b == fch).count();
                if count >= 3 {
                    self.spans.push(Span {
                        range: start..end,
                        kind: TokenKind::CodeFence,
                    });
                    in_fence = Some((fch, count, line_idx));
                    continue;
                }
            }

            if trimmed.starts_with("<!--") && trimmed.trim_end().ends_with("-->") {
                self.spans.push(Span {
                    range: start..end,
                    kind: TokenKind::HtmlComment,
                });
                continue;
            }

            if leading <= 3 && trimmed.starts_with('#') {
                let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
                if (1..=6).contains(&hashes)
                    && (trimmed.len() == hashes
                        || matches!(trimmed.as_bytes()[hashes], b' ' | b'\t'))
                {
                    while let Some(&(prev_level, prev_line)) = heading_stack.last() {
                        if prev_level >= hashes {
                            heading_stack.pop();
                            let fold_end = line_idx.saturating_sub(1);
                            if fold_end > prev_line {
                                self.folds.push(FoldRange::new(prev_line, fold_end));
                            }
                        } else {
                            break;
                        }
                    }
                    heading_stack.push((hashes, line_idx));
                    self.spans.push(Span {
                        range: start..end,
                        kind: TokenKind::Heading,
                    });
                    continue;
                }
            }

            if is_horizontal_rule(trimmed) {
                self.spans.push(Span {
                    range: start..end,
                    kind: TokenKind::HorizontalRule,
                });
                continue;
            }

            if trimmed.starts_with('>') {
                self.spans.push(Span {
                    range: start..end,
                    kind: TokenKind::Quote,
                });
                continue;
            }

            if is_table_separator(trimmed) {
                self.spans.push(Span {
                    range: start..end,
                    kind: TokenKind::TablePipe,
                });
                continue;
            }

            let mut inline_offset = start + leading;
            if let Some(marker_len) = list_marker_len(trimmed) {
                self.spans.push(Span {
                    range: inline_offset..inline_offset + marker_len,
                    kind: TokenKind::ListMarker,
                });
                inline_offset += marker_len;
            }

            if inline_offset < end {
                scan_inline(&text[inline_offset..end], inline_offset, &mut self.spans);
            }
        }

        let last_line = line_starts.len().saturating_sub(1);
        for (_, prev_line) in heading_stack.into_iter().rev() {
            if last_line > prev_line {
                self.folds.push(FoldRange::new(prev_line, last_line));
            }
        }
        self.folds.sort_by_key(|f| (f.start_line, f.end_line));
    }
}

impl Default for PureRustMarkdownHighlighter {
    fn default() -> Self {
        Self::new()
    }
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let mut marker: Option<u8> = None;
    let mut count = 0usize;
    for b in trimmed.bytes() {
        if b == b' ' || b == b'\t' {
            continue;
        }
        if matches!(b, b'-' | b'*' | b'_') {
            if let Some(m) = marker {
                if m != b {
                    return false;
                }
            } else {
                marker = Some(b);
            }
            count += 1;
        } else {
            return false;
        }
    }
    count >= 3
}

fn is_table_separator(trimmed: &str) -> bool {
    if !trimmed.contains('-') || !trimmed.contains('|') {
        return false;
    }
    trimmed
        .bytes()
        .all(|b| matches!(b, b'|' | b'-' | b':' | b' ' | b'\t'))
}

fn list_marker_len(trimmed: &str) -> Option<usize> {
    let bytes = trimmed.as_bytes();
    let base = if bytes.len() >= 2
        && matches!(bytes[0], b'-' | b'*' | b'+')
        && matches!(bytes[1], b' ' | b'\t')
    {
        2
    } else {
        let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0
            && bytes.len() >= digits + 2
            && matches!(bytes[digits], b'.' | b')')
            && matches!(bytes[digits + 1], b' ' | b'\t')
        {
            digits + 2
        } else {
            return None;
        }
    };
    let rest = &trimmed[base..];
    if rest.starts_with("[ ] ") || rest.starts_with("[x] ") || rest.starts_with("[X] ") {
        Some(base + 4)
    } else {
        Some(base)
    }
}

fn scan_inline(s: &str, base: usize, out: &mut Vec<Span>) {
    let bytes = s.as_bytes();
    let n = bytes.len();
    let mut i = 0usize;
    while i < n {
        if bytes[i..].starts_with(b"<!--")
            && let Some(rel_end) = s[i + 4..].find("-->")
        {
            let end = i + 4 + rel_end + 3;
            out.push(Span {
                range: base + i..base + end,
                kind: TokenKind::HtmlComment,
            });
            i = end;
            continue;
        }
        match bytes[i] {
            b'\\' if i + 1 < n => {
                i += 2;
            }
            b'|' => {
                out.push(Span {
                    range: base + i..base + i + 1,
                    kind: TokenKind::TablePipe,
                });
                i += 1;
            }
            b'`' => {
                let tick_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                if let Some(close_rel) = find_closing_ticks(&bytes[i + tick_len..], tick_len) {
                    let end = i + tick_len + close_rel + tick_len;
                    out.push(Span {
                        range: base + i..base + end,
                        kind: TokenKind::Code,
                    });
                    i = end;
                } else {
                    i += tick_len;
                }
            }
            b'*' | b'_' => {
                let ch = bytes[i];
                if i + 1 < n && bytes[i + 1] == ch {
                    if let Some(close_rel) = find_double_delim(&bytes[i + 2..], ch) {
                        let end = i + 2 + close_rel + 2;
                        out.push(Span {
                            range: base + i..base + end,
                            kind: TokenKind::Strong,
                        });
                        i = end;
                        continue;
                    }
                } else if let Some(close_rel) = find_single_delim(&bytes[i + 1..], ch) {
                    let end = i + 1 + close_rel + 1;
                    out.push(Span {
                        range: base + i..base + end,
                        kind: TokenKind::Emphasis,
                    });
                    i = end;
                    continue;
                }
                i += 1;
            }
            b'~' if i + 1 < n && bytes[i + 1] == b'~' => {
                if let Some(close_rel) = find_double_delim(&bytes[i + 2..], b'~') {
                    let end = i + 2 + close_rel + 2;
                    out.push(Span {
                        range: base + i..base + end,
                        kind: TokenKind::Strike,
                    });
                    i = end;
                } else {
                    i += 2;
                }
            }
            b'!' if i + 1 < n && bytes[i + 1] == b'[' => {
                if let Some((text_end, uri_start, uri_end)) = parse_link_at(bytes, i + 1) {
                    out.push(Span {
                        range: base + i..base + text_end + 1,
                        kind: TokenKind::LinkText,
                    });
                    out.push(Span {
                        range: base + uri_start..base + uri_end + 1,
                        kind: TokenKind::LinkUri,
                    });
                    i = uri_end + 1;
                } else {
                    i += 1;
                }
            }
            b'[' => {
                if let Some((text_end, uri_start, uri_end)) = parse_link_at(bytes, i) {
                    out.push(Span {
                        range: base + i..base + text_end + 1,
                        kind: TokenKind::LinkText,
                    });
                    out.push(Span {
                        range: base + uri_start..base + uri_end + 1,
                        kind: TokenKind::LinkUri,
                    });
                    i = uri_end + 1;
                } else {
                    i += 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }
}

fn find_closing_ticks(bytes: &[u8], tick_len: usize) -> Option<usize> {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let count = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if count == tick_len {
                return Some(i);
            }
            i += count;
        } else {
            i += 1;
        }
    }
    None
}

fn find_double_delim(bytes: &[u8], ch: u8) -> Option<usize> {
    if bytes.is_empty() || bytes[0] == b' ' {
        return None;
    }
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == ch && bytes[i + 1] == ch && i > 0 && bytes[i - 1] != b' ' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_single_delim(bytes: &[u8], ch: u8) -> Option<usize> {
    if bytes.is_empty() || bytes[0] == b' ' || bytes[0] == ch {
        return None;
    }
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == ch && i > 0 && bytes[i - 1] != b' ' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn parse_link_at(bytes: &[u8], open_bracket: usize) -> Option<(usize, usize, usize)> {
    let mut i = open_bracket + 1;
    while i < bytes.len() && bytes[i] != b']' {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'[' {
            return None;
        }
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b']' {
        return None;
    }
    let text_end = i;
    if text_end + 1 >= bytes.len() || bytes[text_end + 1] != b'(' {
        return None;
    }
    let uri_start = text_end + 1;
    let mut j = uri_start + 1;
    let mut depth = 1usize;
    while j < bytes.len() && depth > 0 {
        match bytes[j] {
            b'\\' => j += 2,
            b'(' => {
                depth += 1;
                j += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text_end, uri_start, j));
                }
                j += 1;
            }
            _ => j += 1,
        }
    }
    None
}

impl InputHighlighter for PureRustMarkdownHighlighter {
    fn language(&self) -> SharedString {
        "markdown".into()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        self.reparse(&text.to_string());
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.start >= range.end {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut cursor = range.start;
        let first = self.spans.partition_point(|s| s.range.end <= range.start);
        for span in &self.spans[first..] {
            if span.range.start >= range.end {
                break;
            }
            let s_start = span.range.start.max(cursor);
            let s_end = span.range.end.min(range.end);
            if s_start >= s_end {
                continue;
            }
            if s_start > cursor {
                out.push((cursor..s_start, HighlightStyle::default()));
            }
            out.push((s_start..s_end, span.kind.resolve(resolver)));
            cursor = s_end;
        }
        if cursor < range.end {
            out.push((cursor..range.end, HighlightStyle::default()));
        }
        out
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        self.folds.clone()
    }
}

pub fn markdown_highlighter_factory() -> InputHighlighterFactory {
    Rc::new(|lang| {
        if ibis_doc_model::document_types::is_markdown(lang.as_ref()) {
            Some(Box::new(PureRustMarkdownHighlighter::new()))
        } else {
            None
        }
    })
}

// ---------------------------------------------------------------------------
// BaseEditor integration (unified across Document & Marp Presentation screens)
// ---------------------------------------------------------------------------

impl BaseEditor {
    /// True when the active tab is a Markdown document (`.md`/`.markdown`) or Marp deck
    /// eligible for the side-by-side source/preview split view (`view.show-markdown-source`, K0282).
    pub fn is_markdown_document(&self) -> bool {
        if !self.has_document || self.loading || self.xml_view {
            return false;
        }
        if !matches!(self.kind(), Kind::Document | Kind::Presentation) {
            return false;
        }
        if self.source.as_deref().is_some_and(|s| s.raw_markdown().is_some())
            || self.presentation().marp.is_some()
        {
            return true;
        }
        let name = self.file_name.as_deref().or_else(|| {
            #[cfg(not(target_family = "wasm"))]
            {
                self.path.as_deref().and_then(|p| p.file_name()).and_then(|n| n.to_str())
            }
            #[cfg(target_family = "wasm")]
            {
                None
            }
        });
        name.and_then(|n| std::path::Path::new(n).extension())
            .and_then(|e| e.to_str())
            .is_some_and(ibis_doc_model::document_types::is_markdown)
    }

    /// Whether the Markdown source pane is currently shown beside the preview.
    pub fn is_markdown_split_open(&self) -> bool {
        self.markdown_split.is_some()
    }

    /// Whether the Markdown source editor currently differs from the opened/saved source text.
    pub fn is_markdown_split_dirty(&self) -> bool {
        self.markdown_split
            .as_ref()
            .is_some_and(|ms| ms.current_text != ms.clean_text)
    }

    /// Whether `source.raw_markdown()` still reflects the current document (no visual preview edit since).
    fn raw_markdown_matches_document(&self) -> bool {
        self.source.as_deref().and_then(|s| s.raw_markdown()).is_some()
            && self.raw_markdown_serial.unwrap_or(0) == self.document.edit_serial()
    }

    /// Exact UTF-8 Markdown text to write when saving a `.md` / Marp file while split view
    /// is open or after source edits with no subsequent visual edit (K0282 R5 / T07 / T08 / T12).
    pub fn markdown_split_save_text(&self) -> Option<&str> {
        if let Some(ms) = self.markdown_split.as_ref() {
            return Some(ms.current_text.as_str());
        }
        if self.raw_markdown_matches_document() {
            return self.source.as_deref().and_then(|s| s.raw_markdown());
        }
        None
    }

    /// Record the current Markdown source text as clean after a successful save.
    pub fn mark_markdown_split_saved(&mut self) {
        let saved_text = if let Some(ms) = self.markdown_split.as_mut() {
            ms.clean_text = ms.current_text.clone();
            Some(ms.current_text.clone())
        } else {
            None
        };
        // (The source is taken only when there is a text to put in it: a save with no split open keeps it as it is.)
        if let Some(text) = saved_text
            && let Some(source) = self.source.take()
        {
            self.source = Some(source.with_raw_markdown(text));
            self.raw_markdown_serial = Some(self.document.edit_serial());
        }
    }

    /// Whether the Markdown source `EditorState` currently holds keyboard focus.
    pub fn is_markdown_source_focused(&self, window: &Window, cx: &App) -> bool {
        self.markdown_split
            .as_ref()
            .is_some_and(|ms| ms.editor.read(cx).focus_handle(cx).is_focused(window))
    }

    /// Route Undo (`⌘Z` / `Ctrl+Z` / Edit > Undo) to the Markdown source editor when active.
    pub fn markdown_source_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ed) = self.markdown_split.as_ref().map(|ms| ms.editor.clone()) else {
            return false;
        };
        let focused = ed.read(cx).focus_handle(cx).is_focused(window);
        if !focused && (!self.is_markdown_split_dirty() || self.document.can_undo()) {
            return false;
        }
        if !focused {
            ed.update(cx, |s, cx| s.focus(window, cx));
        }
        window.dispatch_action(Box::new(EditorUndo), cx);
        true
    }

    /// Route Redo (`⇧⌘Z` / `Ctrl+Shift+Z` / `Ctrl+Y` / Edit > Redo) to the Markdown source editor when active.
    pub fn markdown_source_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ed) = self.markdown_split.as_ref().map(|ms| ms.editor.clone()) else {
            return false;
        };
        let focused = ed.read(cx).focus_handle(cx).is_focused(window);
        if !focused && (!self.is_markdown_split_dirty() || self.document.can_redo()) {
            return false;
        }
        if !focused {
            ed.update(cx, |s, cx| s.focus(window, cx));
        }
        window.dispatch_action(Box::new(EditorRedo), cx);
        true
    }

    /// Export the current Document or Marp Presentation model as Markdown UTF-8 text.
    fn export_current_markdown(&self) -> Result<String, String> {
        // save-bytes-ok: the text the source pane shows, not the bytes of a file.
        if self.presentation().marp.is_some() {
            Ok(ibis_formats::marp::write::write(self.presentation()))
        } else {
            ibis_formats::markdown::export_presentation_to_markdown(self.presentation())
                .map_err(|e| e.to_string())
        }
    }

    /// Initial UTF-8 source text when opening split mode: exact raw bytes when no visual preview
    /// edit has superseded them, otherwise exported from the current model.
    /// An error when the model cannot be written as Markdown: the pane is then not opened (an empty source would be saved over the file).
    fn initial_markdown_source(&self) -> Result<String, String> {
        if self.raw_markdown_matches_document()
            && let Some(raw) = self.source.as_deref().and_then(|s| s.raw_markdown())
        {
            return Ok(raw.to_string());
        }
        self.export_current_markdown()
    }

    /// Toggle the side-by-side Markdown source & preview split view (`view.show-markdown-source`, K0282).
    pub fn toggle_markdown_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.markdown_split.is_some() {
            let edited = self.markdown_split.take().and_then(|ms| {
                (ms.current_text != ms.clean_text).then_some(ms.current_text)
            });
            if let Some(text) = edited {
                if let Some(source) = self.source.take() {
                    self.source = Some(source.with_raw_markdown(text));
                    self.raw_markdown_serial = Some(self.document.edit_serial());
                }
                self.document.mark_dirty();
            }
            self.focus_surface(window, cx);
            cx.notify();
            window.refresh();
            return;
        }
        if !self.is_markdown_document() {
            return;
        }
        self.commit_pending_edit(window, cx);

        let initial = match self.initial_markdown_source() {
            Ok(text) => text,
            Err(error) => {
                self.status = Some(crate::i18n::format("file.export-failed", &[("error", &error)]).into());
                cx.notify();
                return;
            }
        };
        let readonly = self.is_read_only();
        let doc_serial = self.document.edit_serial();
        let pre_y = (-f32::from(self.workspace_scroll.offset().y)).max(0.0);

        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language("markdown")
                .line_number(true)
                .soft_wrap(true)
                .folding(true)
                .searchable(true)
                .default_value(initial.clone());
            state.set_highlighter_factory(markdown_highlighter_factory(), cx);
            state.set_readonly(readonly, cx);
            state
        });

        let subscription = cx.subscribe_in(&editor, window, |this, ed, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            if this.markdown_split.as_ref().is_some_and(|ms| ms.suppress_source_event) {
                return;
            }
            let text = ed.read(cx).value().to_string();
            if let Some(ms) = this.markdown_split.as_mut() {
                if ms.current_text == text {
                    return;
                }
                ms.current_text = text.clone();
                ms.last_error = None;
            }
            this.apply_markdown_source_to_preview(&text, window, cx);
            cx.notify();
        });

        self.markdown_split = Some(MarkdownSplitState {
            editor,
            current_text: initial.clone(),
            clean_text: initial,
            split_ratio: DEFAULT_SPLIT_RATIO,
            split_drag: None,
            split_container_width: Rc::new(Cell::new(0.0)),
            suppress_source_event: false,
            last_doc_serial: doc_serial,
            last_source_scroll_y: Cell::new(0.0),
            last_preview_scroll_y: Cell::new(pre_y),
            syncing_source_scroll: Cell::new(false),
            last_error: None,
            _subscription: subscription,
        });
        cx.notify();
        window.refresh();
    }

    /// Re-parse `text` into the live Document or Marp Presentation preview without disturbing
    /// `self.document`'s undo stack (so source `EditorState` Undo/Redo restores clean state, T06/T17).
    fn apply_markdown_source_to_preview(&mut self, text: &str, window: &mut Window, _cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        let base_dir = self.path.as_deref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf);
        #[cfg(target_family = "wasm")]
        let base_dir: Option<std::path::PathBuf> = None;

        let kind = self.kind();
        let locale = crate::i18n::language().code();
        let file_name = self.file_name.as_ref().map(|s| s.to_string());

        let parsed = match kind {
            Kind::Presentation => ibis_formats::marp::open(text.as_bytes(), base_dir.as_deref()),
            Kind::Document => {
                let prev_view_mode = self
                    .presentation()
                    .flow
                    .as_ref()
                    .map(|f| f.view_mode)
                    .unwrap_or(ibis_doc_model::DocumentViewMode::Web);
                ibis_formats::markdown::open_markdown_with_base_dir_for_locale(
                    text.as_bytes().to_vec(),
                    base_dir.as_deref(),
                    locale,
                )
                .map(|mut opened| {
                    if let Some(flow) = opened.presentation.flow.as_mut() {
                        Arc::make_mut(flow).view_mode = prev_view_mode;
                    }
                    opened
                })
            }
            _ => return,
        };

        match parsed {
            Ok(mut opened) => {
                let old_slide_idx = self.presentation().slide_index(self.current_slide).unwrap_or(0);
                // Preserve any newly decoded media in Resources.
                for m in &opened.presentation.media {
                    if !self.resources.has_picture(m.id) {
                        self.resources.add_shared_picture(m.id, m.format, &m.data);
                    }
                }
                let text_system = window.text_system().clone();
                for (_, driver) in crate::format::drivers() {
                    driver.prepare_model(
                        &mut opened.presentation,
                        &self.resources,
                        &text_system,
                        file_name.as_deref(),
                        false,
                    );
                }
                let new_slide_id = opened
                    .presentation
                    .slides
                    .get(old_slide_idx)
                    .or_else(|| opened.presentation.slides.first())
                    .map(|s| s.id)
                    .unwrap_or(ibis_doc_model::SlideId(0));
                *self.document.presentation_mut() = opened.presentation;
                // The steps of the history were made on the model just replaced: undone on the new one, they would change other
                // shapes or fail. The source pane keeps its own history (its Undo/Redo), so the document's is dropped here, and
                // the document stays changed when it was (the file on disk is not what it shows).
                let was_dirty = self.document.is_dirty();
                self.document.reset_history();
                if was_dirty {
                    self.document.mark_dirty();
                }
                self.set_current_slide(new_slide_id);
                crate::format::with_format!(self, relayout_if_changed(self));
                let serial = self.document.edit_serial();
                if let Some(ms) = self.markdown_split.as_mut() {
                    ms.last_doc_serial = serial;
                    ms.last_error = None;
                }
            }
            Err(err) => {
                if let Some(ms) = self.markdown_split.as_mut() {
                    ms.last_error = Some(err.to_string().into());
                }
            }
        }
    }

    /// Synchronize edits made directly in the right-hand preview back into the left-hand source
    /// editor so both panes and the saved file always agree (K0282 R6 / T09).
    pub(crate) fn sync_markdown_split_from_visual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current_serial = self.document.edit_serial();
        let needs_sync = self
            .markdown_split
            .as_ref()
            .is_some_and(|ms| ms.last_doc_serial != current_serial);
        if !needs_sync {
            return;
        }
        let exported = match self.export_current_markdown() {
            Ok(text) => text,
            Err(err) => {
                if let Some(ms) = self.markdown_split.as_mut() {
                    ms.last_doc_serial = current_serial;
                    ms.last_error = Some(err.into());
                }
                return;
            }
        };
        let editor = if let Some(ms) = self.markdown_split.as_mut() {
            ms.last_doc_serial = current_serial;
            if ms.current_text == exported {
                return;
            }
            ms.current_text = exported.clone();
            ms.suppress_source_event = true;
            ms.editor.clone()
        } else {
            return;
        };
        editor.update(cx, |state, cx| {
            state.set_value(exported, window, cx);
        });
        if let Some(ms) = self.markdown_split.as_mut() {
            ms.suppress_source_event = false;
        }
    }

    /// Bidirectional scroll synchronization between the source pane and preview pane (K0282 R7 / T10).
    pub(crate) fn sync_markdown_split_scroll(&self, cx: &mut Context<Self>) {
        if self.kind() != Kind::Document {
            return;
        }
        let Some(ms) = self.markdown_split.as_ref() else {
            return;
        };
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else {
            return;
        };
        let pre_max = (f32::from(content.size.height) - f32::from(ws.size.height)).max(0.0);
        let pre_y = (-f32::from(self.workspace_scroll.offset().y)).max(0.0);

        let (src_y, line_h, src_view_h, total_lines, visible_rows, src_max) = {
            let ed_ref = ms.editor.read(cx);
            let src_y = (-f32::from(ed_ref.scroll_offset().y)).max(0.0);
            let line_h = ed_ref.line_height().map(f32::from).unwrap_or(20.0).max(1.0);
            let src_view_h = f32::from(ed_ref.input_bounds().size.height);
            let total_lines = ed_ref.text().lines_len().max(1);
            let visible_rows = ed_ref.visible_row_range();
            let src_max = ((total_lines as f32) * line_h - src_view_h).max(0.0);
            (src_y, line_h, src_view_h, total_lines, visible_rows, src_max)
        };

        if ms.syncing_source_scroll.replace(false) {
            ms.last_source_scroll_y.set(src_y);
            ms.last_preview_scroll_y.set(pre_y);
            return;
        }

        let prev_src = ms.last_source_scroll_y.get();
        let prev_pre = ms.last_preview_scroll_y.get();

        if (src_y - prev_src).abs() > 0.5 && pre_max > 1.0 {
            let at_bottom = visible_rows.is_some_and(|r| r.end >= total_lines) && src_y > 0.0;
            let frac = if src_y <= 1.0 {
                0.0
            } else if at_bottom || (src_max > 1.0 && src_y >= src_max - 1.0) {
                1.0
            } else if src_max > 1.0 {
                (src_y / src_max).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let target_pre = (frac * pre_max).clamp(0.0, pre_max);
            let off = self.workspace_scroll.offset();
            self.workspace_scroll.set_offset(point(off.x, px(-target_pre)));
            ms.last_source_scroll_y.set(src_y);
            ms.last_preview_scroll_y.set(target_pre);
        } else if (pre_y - prev_pre).abs() > 0.5 && src_view_h > 1.0 {
            let frac = if pre_max > 1.0 { (pre_y / pre_max).clamp(0.0, 1.0) } else { 0.0 };
            let target_src = if frac >= 0.995 {
                // Clamp in EditorState::set_scroll_offset snaps this to exact bottom even with soft-wrap.
                ((total_lines as f32) * line_h * 4.0).max(src_max + 10_000.0)
            } else if frac <= 0.001 {
                0.0
            } else {
                frac * src_max
            };
            let ed = ms.editor.clone();
            ms.last_preview_scroll_y.set(pre_y);
            ms.syncing_source_scroll.set(true);
            ed.update(cx, |state, cx| {
                state.set_scroll_offset(point(px(0.0), px(-target_src)), cx);
            });
        }
    }

    /// Wrap `preview` with the left-hand Markdown source pane and draggable vertical divider (K0282).
    pub(crate) fn render_markdown_split_body(
        &mut self,
        preview: AnyElement,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(ms) = self.markdown_split.as_ref() else {
            return preview;
        };
        let editor = ms.editor.clone();
        let ratio = clamp_split_ratio(ms.split_ratio);
        let dragging = ms.split_drag.is_some();
        let container_width = ms.split_container_width.clone();
        let last_error = ms.last_error.clone();
        let theme = cx.theme().clone();
        let border = theme.border;
        let surface = theme.background;
        let divider_hover = theme.accent;
        let error_bg = crate::palette::rgb(0xfef2f2);
        let error_fg = crate::palette::rgb(0xb91c1c);

        let left_width = {
            let w = container_width.get();
            if w > 100.0 {
                px(((w - 4.0) * ratio).clamp(160.0, (w - 164.0).max(160.0)))
            } else {
                px((self.body_width.max(400.0) - 4.0) * ratio)
            }
        };

        let width_observer = container_width.clone();
        let measure_layer = canvas(
            |_, _, _| {},
            move |bounds, _, _, _| {
                width_observer.set(f32::from(bounds.size.width));
            },
        )
        .absolute()
        .inset_0();

        let source_pane = div()
            .id("markdown-source-pane")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(left_width)
            .min_w(px(160.0))
            .h_full()
            .min_h_0()
            .bg(surface)
            .when_some(last_error, |d, err| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .px_2()
                        .py_1()
                        .bg(error_bg)
                        .text_color(error_fg)
                        .text_xs()
                        .child(err),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .h_full()
                    .child(
                        Editor::new(&editor)
                            .h(relative(1.0))
                            .appearance(false)
                            .bordered(false),
                    ),
            );

        let divider = div()
            .id("markdown-split-divider")
            .flex_shrink_0()
            .w(px(4.0))
            .h_full()
            .bg(if dragging { divider_hover } else { border })
            .hover(move |s| s.bg(divider_hover))
            .cursor_col_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(ms) = this.markdown_split.as_mut() {
                        ms.split_drag = Some((f32::from(event.position.x), ms.split_ratio));
                    }
                    cx.notify();
                }),
            );

        let preview_pane = div()
            .id("markdown-preview-pane")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .child(preview);

        div()
            .id("markdown-split-container")
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .w_full()
            .h_full()
            .min_w_0()
            .min_h_0()
            .child(measure_layer)
            .child(source_pane)
            .child(divider)
            .child(preview_pane)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let Some(ms) = this.markdown_split.as_mut() else {
                    return;
                };
                let Some((start_x, start_ratio)) = ms.split_drag else {
                    return;
                };
                let total_w = ms.split_container_width.get();
                if total_w > 100.0 {
                    let dx = f32::from(event.position.x) - start_x;
                    ms.split_ratio = clamp_split_ratio(start_ratio + dx / total_w);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if let Some(ms) = this.markdown_split.as_mut()
                        && ms.split_drag.take().is_some()
                    {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if let Some(ms) = this.markdown_split.as_mut()
                        && ms.split_drag.take().is_some()
                    {
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn clamp_split_ratio_bounds_and_non_finite() {
        assert_eq!(clamp_split_ratio(0.05), MIN_SPLIT_RATIO);
        assert_eq!(clamp_split_ratio(0.95), MAX_SPLIT_RATIO);
        assert_eq!(clamp_split_ratio(0.50), 0.50);
        assert_eq!(clamp_split_ratio(f32::NAN), DEFAULT_SPLIT_RATIO);
        assert_eq!(clamp_split_ratio(f32::INFINITY), DEFAULT_SPLIT_RATIO);
    }

    #[core::prelude::v1::test]
    fn pure_rust_highlighter_tokens_and_folds() {
        let md = "---\nmarp: true\n---\n\n# Title\n\nBody **bold** *em* ~~strike~~ `code` [lbl](https://example.com)\n\n> quote\n- item\n\n```rust\nfn main() {}\n```\n\n$$\nE = mc^2\n$$\n";
        let mut h = PureRustMarkdownHighlighter::new();
        h.reparse(md);
        let kinds: Vec<TokenKind> = h.spans.iter().map(|s| s.kind).collect();
        for expected in [
            TokenKind::FrontmatterDelimiter,
            TokenKind::FrontmatterKey,
            TokenKind::Heading,
            TokenKind::Strong,
            TokenKind::Emphasis,
            TokenKind::Strike,
            TokenKind::Code,
            TokenKind::LinkText,
            TokenKind::LinkUri,
            TokenKind::Quote,
            TokenKind::ListMarker,
            TokenKind::CodeFence,
            TokenKind::MathBlock,
        ] {
            assert!(kinds.contains(&expected), "missing token kind {expected:?} in {kinds:?}");
        }
        assert!(h.folds.len() >= 2, "expected frontmatter + heading/fence folds, got {:?}", h.folds);
        for span in &h.spans {
            assert!(span.range.start < span.range.end && span.range.end <= md.len());
            assert!(md.is_char_boundary(span.range.start) && md.is_char_boundary(span.range.end));
        }
    }
}
