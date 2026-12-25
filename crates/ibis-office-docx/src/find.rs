// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 検索と置換 (R1, R2): finding text in the document and replacing it, and
//! the sidebar panel that does it (編集 > 検索と置換…, ⇧⌘H).
//!
//! A match is within one paragraph (across its runs), or ends with the
//! paragraph's mark (`^p`). Replacing keeps the formatting of the match's
//! first character, as Word does.
//!
//! Word's special characters in what is searched for and what replaces it:
//! `^p` the paragraph mark (in a search, only at its end), `^t` a tab,
//! `^l` a line break, `^m` a page break, `^n` a column break,
//! `^s` a non-breaking space, `^-` an optional hyphen, `^~` a non-breaking hyphen,
//! `^+` an em dash, `^=` an en dash, `^^` a caret.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::button::{ButtonVariants as _};
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::flow_command::{self, ParaChange, RunChange};
use ibis_doc_model::{Block, FlowAlign, FlowCommand, FlowDocument, FlowPos, InsertFormat, Rgb};

use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use crate::ext::*;

/// Key context of the find panel (the keys work with its fields focused).
pub(crate) const FIND_PANEL_CONTEXT: &str = "DocumentFindPanel";

/// 検索の方向 (Word: 検索オプション > 検索の方向 / Search Direction: All, Down, Up).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum SearchDirection {
    #[default]
    All,
    Down,
    Up,
}

/// 検索対象の範囲 (Word: 検索オプション > 検索する場所 / Search in).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum SearchScope {
    #[default]
    All,
    Main,
    HeaderFooter,
    Notes,
    Comments,
    Selection,
}

/// 書式・スタイルによる検索条件 (Word: 検索オプション > 書式 / Find Format).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FindFormatting {
    pub(crate) bold: Option<bool>,
    pub(crate) italic: Option<bool>,
    pub(crate) underline: Option<bool>,
    pub(crate) strike: Option<bool>,
    pub(crate) color: Option<Rgb>,
    pub(crate) highlight: Option<Option<Rgb>>,
    pub(crate) align: Option<FlowAlign>,
    pub(crate) style: Option<String>,
}

impl FindFormatting {
    pub(crate) fn is_empty(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strike.is_none()
            && self.color.is_none()
            && self.highlight.is_none()
            && self.align.is_none()
            && self.style.is_none()
    }

    pub(crate) fn has_character_formatting(&self) -> bool {
        self.bold.is_some()
            || self.italic.is_some()
            || self.underline.is_some()
            || self.strike.is_some()
            || self.color.is_some()
            || self.highlight.is_some()
    }

    pub(crate) fn matches_para(&self, doc: &FlowDocument, p: &ibis_doc_model::FlowParagraph) -> bool {
        if let Some(al) = self.align {
            if p.align != al {
                return false;
            }
        }
        if let Some(ref target) = self.style {
            let p_style_id = p.style.as_deref().unwrap_or("Normal");
            let target_id = resolve_style_id(doc, target);
            let mut matched = p_style_id.eq_ignore_ascii_case(&target_id);
            if !matched {
                if let Some(s) = doc.styles.styles.get(p_style_id) {
                    matched = s.name.eq_ignore_ascii_case(target);
                }
            }
            if !matched {
                return false;
            }
        }
        true
    }

    pub(crate) fn matches_run_style(&self, style: &ibis_doc_model::FlowRunStyle) -> bool {
        if let Some(b) = self.bold {
            if style.bold != b {
                return false;
            }
        }
        if let Some(it) = self.italic {
            if style.italic != it {
                return false;
            }
        }
        if let Some(u) = self.underline {
            if style.underline != u {
                return false;
            }
        }
        if let Some(st) = self.strike {
            if style.strike != st {
                return false;
            }
        }
        if let Some(c) = self.color {
            if style.color != c {
                return false;
            }
        }
        if let Some(hl) = self.highlight {
            if style.highlight != hl {
                return false;
            }
        }
        true
    }

    pub(crate) fn description(&self) -> String {
        let mut parts = Vec::new();
        if let Some(b) = self.bold {
            parts.push(if b { crate::shell::i18n::text("_shell.bold") } else { crate::shell::i18n::text("_docx.not-bold") }.to_string());
        }
        if let Some(it) = self.italic {
            parts.push(if it { crate::shell::i18n::text("docx.find.format.italic") } else { crate::shell::i18n::text("_docx.not-italic") }.to_string());
        }
        if let Some(u) = self.underline {
            parts.push(if u { crate::shell::i18n::text("docx.find.format.underline") } else { crate::shell::i18n::text("_docx.not-underline") }.to_string());
        }
        if let Some(st) = self.strike {
            parts.push(if st { crate::shell::i18n::text("docx.find.format.strike") } else { crate::shell::i18n::text("_docx.not-strikethrough") }.to_string());
        }
        if let Some(c) = self.color {
            parts.push(format!("#{:06x}", c.0));
        }
        if let Some(ref st) = self.style {
            parts.push(crate::shell::i18n::format("_docx.style-st", &[("st", &st)]));
        }
        parts.join(", ")
    }
}

/// 書式・スタイルによる置換条件 (Word: 置換オプション > 書式 / Replace Format).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReplaceFormatting {
    pub(crate) bold: Option<bool>,
    pub(crate) italic: Option<bool>,
    pub(crate) underline: Option<bool>,
    pub(crate) strike: Option<bool>,
    pub(crate) color: Option<Rgb>,
    pub(crate) highlight: Option<Option<Rgb>>,
    pub(crate) align: Option<FlowAlign>,
    pub(crate) style: Option<String>,
}

impl ReplaceFormatting {
    pub(crate) fn is_empty(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strike.is_none()
            && self.color.is_none()
            && self.highlight.is_none()
            && self.align.is_none()
            && self.style.is_none()
    }

    pub(crate) fn description(&self) -> String {
        let mut parts = Vec::new();
        if let Some(b) = self.bold {
            parts.push(if b { crate::shell::i18n::text("_shell.bold") } else { crate::shell::i18n::text("_docx.remove-bold") }.to_string());
        }
        if let Some(it) = self.italic {
            parts.push(if it { crate::shell::i18n::text("docx.find.format.italic") } else { crate::shell::i18n::text("_docx.remove-italic") }.to_string());
        }
        if let Some(u) = self.underline {
            parts.push(if u { crate::shell::i18n::text("docx.find.format.underline") } else { crate::shell::i18n::text("_docx.remove-underline") }.to_string());
        }
        if let Some(st) = self.strike {
            parts.push(if st { crate::shell::i18n::text("docx.find.format.strike") } else { crate::shell::i18n::text("_docx.remove-strikethrough") }.to_string());
        }
        if let Some(c) = self.color {
            parts.push(format!("#{:06x}", c.0));
        }
        if let Some(ref st) = self.style {
            parts.push(crate::shell::i18n::format("_docx.style-st", &[("st", &st)]));
        }
        parts.join(", ")
    }
}

pub(crate) fn resolve_style_id(doc: &FlowDocument, name_or_id: &str) -> String {
    if doc.styles.styles.contains_key(name_or_id) {
        name_or_id.to_string()
    } else if let Some(id) = doc.styles.paragraph_style_named(name_or_id) {
        id.to_string()
    } else {
        name_or_id.to_string()
    }
}

/// The panel's fields and what the last search found.
pub struct FindState {
    /// The fields and their keys, the one part of the three screens (`find_fields.rs`): `query`, `replacement` and `replace_mode` are read and set through it.
    pub fields: crate::shell::find_fields::FindFields,
    pub matches: Vec<(FlowPos, FlowPos)>,
    /// The match shown (selected).
    pub current: Option<usize>,
    pub(crate) wildcards: bool,
    pub(crate) direction: SearchDirection,
    pub(crate) scope: SearchScope,
    pub(crate) selection_range: Option<(FlowPos, FlowPos)>,
    pub(crate) last_query: String,
    pub(crate) find_format: FindFormatting,
    pub(crate) replace_format: ReplaceFormatting,
    pub(crate) format_section_open: bool,
}

impl std::ops::Deref for FindState {
    type Target = crate::shell::find_fields::FindFields;
    fn deref(&self) -> &Self::Target {
        &self.fields
    }
}

impl std::ops::DerefMut for FindState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.fields
    }
}

/// What the document screen does with the keys of the find fields: the text is found as it is typed, Enter and Shift+Enter walk the matches (Up searches the other way round).
const FIND_HOOKS: crate::shell::find_fields::FindHooks = crate::shell::find_fields::FindHooks {
    changed: |this, text, _, _, cx| {
        this.find_text(text, cx);
    },
    step: |this, previous, _, cx| {
        let forward = this.doc_state().and_then(|s| s.find.as_ref()).map_or(true, |f| f.direction != SearchDirection::Up);
        this.find_next(forward != previous, cx);
    },
    line_breaks: false,
};

/// The paragraphs searched, in order: the body (with its tables), the
/// section-owned/default/first/even headers and footers, notes, and comments.
pub(super) fn paragraphs(view: &crate::flow_layout::MarkupView, doc: &FlowDocument, scope: SearchScope) -> Vec<(u32, Vec<(usize, char)>)> {
    // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
    fn walk(view: &crate::flow_layout::MarkupView, blocks: &[Block], out: &mut Vec<(u32, Vec<(usize, char)>)>) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => out.push((p.id, super::editing::searched_chars(view, p))),
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(view, &cell.blocks, out);
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    match scope {
        SearchScope::All | SearchScope::Selection => {
            walk(view, &doc.body, &mut out);
            for block in &doc.body {
                if let Block::Paragraph(p) = block && let Some(section) = &p.section {
                    for blocks in section.parts.iter().flatten() { walk(view, blocks, &mut out); }
                }
            }
            for blocks in [&doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even] {
                walk(view, blocks, &mut out);
            }
            for notes in [&doc.footnotes, &doc.endnotes] {
                for note in notes { walk(view, &note.blocks, &mut out); }
            }
            for comment in &doc.comments {
                walk(view, &comment.blocks, &mut out);
            }
        }
        SearchScope::Main => {
            walk(view, &doc.body, &mut out);
        }
        SearchScope::HeaderFooter => {
            for block in &doc.body {
                if let Block::Paragraph(p) = block && let Some(section) = &p.section {
                    for blocks in section.parts.iter().flatten() { walk(view, blocks, &mut out); }
                }
            }
            for blocks in [&doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even] {
                walk(view, blocks, &mut out);
            }
        }
        SearchScope::Notes => {
            for notes in [&doc.footnotes, &doc.endnotes] {
                for note in notes { walk(view, &note.blocks, &mut out); }
            }
        }
        SearchScope::Comments => {
            for comment in &doc.comments {
                walk(view, &comment.blocks, &mut out);
            }
        }
    }
    // An inherited part is searched once, rather than once per displayed page.
    let mut seen = std::collections::HashSet::new();
    out.retain(|(id, _)| seen.insert(*id));
    out
}

/// Compares two positions in document order based on paragraph list order.
pub(crate) fn pos_cmp(paras_order: &[u32], a: FlowPos, b: FlowPos) -> std::cmp::Ordering {
    if a.para == b.para {
        a.offset.cmp(&b.offset)
    } else {
        let ia = paras_order.iter().position(|&id| id == a.para).unwrap_or(usize::MAX);
        let ib = paras_order.iter().position(|&id| id == b.para).unwrap_or(usize::MAX);
        ia.cmp(&ib)
    }
}

/// Every match of `query` (ignoring case), in order.
pub fn find_all(view: &crate::flow_layout::MarkupView, doc: &FlowDocument, query: &str) -> Vec<(FlowPos, FlowPos)> {
    find_all_with_options(view, doc, query, false, false, false, SearchScope::All, None, None)
}

/// `text` with Word's special characters made the characters they stand
/// for (`^p` paragraph mark, `^t` tab, `^l` line break, `^m` page break,
/// `^n` column break, `^s` non-breaking space, `^-` optional hyphen,
/// `^~` non-breaking hyphen, `^+` em dash, `^=` en dash, `^^` caret).
pub fn special_characters(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '^' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('p' | 'P') => out.push('\n'),
            Some('t' | 'T') => out.push('\t'),
            Some('l' | 'L') => out.push('\u{b}'),
            Some('m' | 'M') => out.push('\u{c}'),
            Some('n' | 'N') => out.push('\u{e}'),
            Some('s' | 'S') => out.push('\u{a0}'),
            Some('-') => out.push('\u{ad}'),
            Some('~') => out.push('\u{2011}'),
            Some('+') => out.push('\u{2014}'),
            Some('=') => out.push('\u{2013}'),
            Some('^') => out.push('^'),
            Some(other) => {
                out.push('^');
                out.push(other);
            }
            None => out.push('^'),
        }
    }
    out
}

/// The paragraph after paragraph `id` in the same list of blocks (the
/// body, a cell, a header, a note), if the next block is one.
fn next_in_list(doc: &FlowDocument, id: u32) -> Option<u32> {
    // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
    fn walk(blocks: &[Block], id: u32) -> Option<Option<u32>> {
        for (i, b) in blocks.iter().enumerate() {
            match b {
                Block::Paragraph(p) if p.id == id => return Some(match blocks.get(i + 1) {
                    Some(Block::Paragraph(next)) => Some(next.id),
                    _ => None,
                }),
                Block::Table(t) => {
                    for cell in t.rows.iter().flat_map(|r| &r.cells) {
                        if let Some(found) = walk(&cell.blocks, id) {
                            return Some(found);
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }
    let mut lists: Vec<&[Block]> = vec![&doc.body, &doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even];
    for block in &doc.body {
        if let Block::Paragraph(p) = block && let Some(section) = &p.section {
            lists.extend(section.parts.iter().flatten().map(Vec::as_slice));
        }
    }
    for notes in [&doc.footnotes, &doc.endnotes] {
        lists.extend(notes.iter().map(|n| n.blocks.as_slice()));
    }
    for comment in &doc.comments {
        lists.push(comment.blocks.as_slice());
    }
    lists.into_iter().find_map(|l| walk(l, id)).flatten()
}

pub(crate) fn find_all_with_options(
    view: &crate::flow_layout::MarkupView,
    doc: &FlowDocument,
    query: &str,
    case_sensitive: bool,
    whole_words: bool,
    wildcards: bool,
    scope: SearchScope,
    selection_range: Option<(FlowPos, FlowPos)>,
    find_format: Option<&FindFormatting>,
) -> Vec<(FlowPos, FlowPos)> {
    let empty_fmt = FindFormatting::default();
    let fmt = find_format.unwrap_or(&empty_fmt);
    if query.is_empty() && fmt.is_empty() {
        return Vec::new();
    }
    if scope == SearchScope::Selection && selection_range.is_none() {
        return Vec::new();
    }
    let paras = paragraphs(view, doc, scope);
    let mut out = Vec::new();

    if query.is_empty() {
        // 書式のみの検索: 書式条件に一致する連続した範囲を収集
        for (id, text) in paras {
            let Some(p) = flow_command::paragraph(doc, id) else { continue };
            if !fmt.matches_para(doc, p) { continue; }
            if fmt.has_character_formatting() {
                let mut start: Option<usize> = None;
                let mut prev_offset = 0;
                for &(offset, _) in &text {
                    let (_, _, style) = super::editing::visible_format_at(view, p, offset + 1);
                    if fmt.matches_run_style(&style) {
                        if start.is_none() {
                            start = Some(offset);
                        }
                        prev_offset = offset;
                    } else if let Some(s) = start {
                        out.push((FlowPos::new(id, s), FlowPos::new(id, prev_offset + 1)));
                        start = None;
                    }
                }
                if let Some(s) = start {
                    out.push((FlowPos::new(id, s), FlowPos::new(id, prev_offset + 1)));
                }
            } else if p.len() > 0 {
                out.push((FlowPos::new(id, 0), FlowPos::new(id, p.len())));
            }
        }
    } else if wildcards {
        let Ok(pattern) = super::wildcard::parse_wildcard(query) else {
            return Vec::new();
        };
        for (id, text) in paras {
            let text_chars: Vec<char> = text.iter().map(|(_, c)| *c).collect();
            let matches = super::wildcard::find_all_matches(&text_chars, &pattern, case_sensitive);
            for m in matches {
                if m.start >= text.len() && m.end >= text.len() {
                    continue;
                }
                let from = text.get(m.start).map_or(0, |x| x.0);
                let to = if m.end < text.len() {
                    text[m.end].0
                } else {
                    text.last().map_or(0, |x| x.0 + 1)
                };
                out.push((FlowPos::new(id, from), FlowPos::new(id, to)));
            }
        }
    } else {
        let query = special_characters(query);
        // `^p` ends the match at the paragraph's end (and selects its mark).
        let (query, paragraph_mark) = match query.strip_suffix('\n') {
            Some(rest) => (rest.to_string(), true),
            None => (query, false),
        };
        if !query.contains('\n') && (!query.is_empty() || paragraph_mark) {
            let needle: Vec<char> = if case_sensitive { query.chars().collect() } else { query.chars().flat_map(char::to_lowercase).collect() };
            for (id, text) in paras {
                if paragraph_mark {
                    // The text just before the mark, then the mark (to the start of
                    // the next paragraph, which the paragraph joins if replaced).
                    let Some(next) = next_in_list(doc, id) else { continue };
                    let len = flow_command::paragraph(doc, id).map_or(0, |p| p.len());
                    let lower: Vec<(usize, char)> = if case_sensitive { text.clone() } else { text.iter().flat_map(|&(o, c)| c.to_lowercase().map(move |c| (o, c))).collect() };
                    if lower.len() >= needle.len() && lower[lower.len() - needle.len()..].iter().map(|(_, c)| *c).eq(needle.iter().copied()) {
                        let start = lower.len() - needle.len();
                        let begins_character = start == 0 || lower[start - 1].0 != lower.get(start).map_or(usize::MAX, |x| x.0);
                        if begins_character {
                            let from = lower.get(start).map_or(len, |x| x.0);
                            out.push((FlowPos::new(id, from), FlowPos::new(next, 0)));
                        }
                    }
                    continue;
                }
                // Lowercase both sides fully and carry each scalar's model position.
                // Expansions such as İ -> i + combining dot still select one source
                // character; replacement must never select part of that expansion.
                let lower: Vec<(usize, char)> = if case_sensitive { text.clone() } else { text.iter().flat_map(|&(offset, c)| c.to_lowercase().map(move |c| (offset, c))).collect() };
                let mut i = 0;
                while i + needle.len() <= lower.len() {
                    let end = i + needle.len();
                    let begins_character = i == 0 || lower[i - 1].0 != lower[i].0;
                    let ends_character = end == lower.len() || lower[end - 1].0 != lower[end].0;
                    // Token boundaries: ASCII/Unicode punctuation, brackets, quotes, control, and spaces separate words.
                    // Alphanumeric characters, underscores, and natural script letters remain word characters.
                    let word_separator = |c: char| {
                        c.is_whitespace()
                            || (c.is_ascii_punctuation() && c != '_')
                            || c.is_control()
                            || matches!(c,
                                '\u{2000}'..='\u{206f}' // General Punctuation (quotes, dashes, ellipses, etc.)
                                | '\u{3000}'..='\u{303f}' // CJK Symbols and Punctuation (「」『』【】、。・など)
                                | '\u{ff01}'..='\u{ff0f}' // Fullwidth symbols ！＂＃＄％＆＇（）＊＋，－．／
                                | '\u{ff1a}'..='\u{ff20}' // Fullwidth symbols ：；＜＝＞？＠
                                | '\u{ff3b}'..='\u{ff40}' // Fullwidth symbols ［＼］＾＿｀
                                | '\u{ff5b}'..='\u{ff65}' // Fullwidth symbols ｛｜｝～｟｠｡｢｣､･
                            )
                    };
                    let word_char = |c: char| !word_separator(c);
                    let complete_word = !whole_words || {
                        let first = text.partition_point(|(o, _)| *o < lower[i].0);
                        let last = text.partition_point(|(o, _)| *o <= lower[end - 1].0);
                        first.checked_sub(1).and_then(|j| text.get(j)).is_none_or(|(_, c)| !word_char(*c)) &&
                            text.get(last).is_none_or(|(_, c)| !word_char(*c))
                    };
                    // A match begins and ends between two clusters (Word 365, K0121 C01: the base of an IVS, of a mark, of a skin tone, a member of a family are not found by themselves;
                    // the regional indicators of a flag are no cluster to its Find, `joins_previous` knows no flags).
                    let boundary = |at: usize| {
                        at == 0 || at >= text.len() || !crate::render::rich_text::joins_previous(Some(text[at - 1].1), text[at].1)
                    };
                    let first_char = text.partition_point(|(o, _)| *o < lower[i].0);
                    let after_char = text.partition_point(|(o, _)| *o <= lower[end - 1].0);
                    let on_clusters = boundary(first_char) && boundary(after_char);
                    if begins_character && ends_character && on_clusters && complete_word && lower[i..end].iter().map(|(_, c)| *c).eq(needle.iter().copied()) {
                        out.push((FlowPos::new(id, lower[i].0), FlowPos::new(id, lower[end - 1].0 + 1)));
                        i = end;
                    } else {
                        i += 1;
                    }
                }
                // Also match inside math formulas (OMML and MathType #403 R12), selecting the math run.
                if let Some(p) = flow_command::paragraph(doc, id) {
                    let needle_str: String = needle.iter().collect();
                    let mut math_hits: Vec<(FlowPos, FlowPos)> = Vec::new();
                    let mut run_off = 0usize;
                    for r in &p.runs {
                        let rlen = r.len();
                        let hidden_del = r.revision.as_ref().is_some_and(|v| v.kind.is_delete());
                        if !hidden_del
                            && let ibis_doc_model::FlowRunKind::Math { math, .. } = &r.kind
                        {
                            let linear = math.linear();
                            let hay = if case_sensitive { linear } else { linear.to_lowercase() };
                            if !needle_str.is_empty() && hay.contains(&needle_str) {
                                math_hits.push((FlowPos::new(id, run_off), FlowPos::new(id, run_off + rlen)));
                            }
                        }
                        run_off += rlen;
                    }
                    if !math_hits.is_empty() {
                        let start_idx = out.iter().position(|(a, _)| a.para == id).unwrap_or(out.len());
                        out.extend(math_hits);
                        out[start_idx..].sort_by_key(|(a, b)| (a.offset, b.offset));
                    }
                }
            }
        }
    }

    // 文字列検索 + 書式条件が指定されている場合、書式条件に合致するもののみに絞り込む
    if !query.is_empty() && !fmt.is_empty() {
        out.retain(|&(from, to)| {
            let Some(p) = flow_command::paragraph(doc, from.para) else { return false };
            if !fmt.matches_para(doc, p) { return false; }
            if fmt.has_character_formatting() {
                for off in from.offset..to.offset {
                    let (_, _, style) = super::editing::visible_format_at(view, p, off + 1);
                    if !fmt.matches_run_style(&style) {
                        return false;
                    }
                }
            }
            true
        });
    }

    if scope == SearchScope::Selection {
        if let Some((a, b)) = selection_range {
            let paras_order: Vec<u32> = paragraphs(view, doc, SearchScope::All).into_iter().map(|(id, _)| id).collect();
            let (sel_start, sel_end) = if pos_cmp(&paras_order, a, b) == std::cmp::Ordering::Greater { (b, a) } else { (a, b) };
            out.retain(|&(from, to)| {
                pos_cmp(&paras_order, from, sel_start) != std::cmp::Ordering::Less
                    && pos_cmp(&paras_order, to, sel_end) != std::cmp::Ordering::Greater
            });
        } else {
            out.clear();
        }
    }

    out
}

/// ワイルドカード置換において、該当マッチに対する置換文字列（`\1`, `\2`, `^&` 等）を展開する。
pub(crate) fn expand_replacement_for_match(
    view: &crate::flow_layout::MarkupView,
    doc: &FlowDocument,
    a: FlowPos,
    b: FlowPos,
    query: &str,
    replacement_template: &str,
    case_sensitive: bool,
) -> String {
    let Some(p) = flow_command::paragraph(doc, a.para) else {
        return special_characters(replacement_template);
    };
    let chars_with_pos = super::editing::searched_chars(view, p);
    let text_chars: Vec<char> = chars_with_pos.iter().map(|(_, c)| *c).collect();
    let Ok(pattern) = super::wildcard::parse_wildcard(query) else {
        return special_characters(replacement_template);
    };
    let matches = super::wildcard::find_all_matches(&text_chars, &pattern, case_sensitive);
    for m in matches {
        let m_from = chars_with_pos.get(m.start).map_or(0, |x| x.0);
        let m_to = if m.end < chars_with_pos.len() {
            chars_with_pos[m.end].0
        } else {
            chars_with_pos.last().map_or(0, |x| x.0 + 1)
        };
        if m_from == a.offset && m_to == b.offset {
            let specials = special_characters(replacement_template);
            return super::wildcard::expand_wildcard_replacement(&specials, &text_chars, &m.captures);
        }
    }
    special_characters(replacement_template)
}

/// What "Replace All" changes in the text boxes of the document's every part, in their order (K0369): the box's place, where the match begins in its text, its length and what goes there. The
/// text of a box is searched as the lines of a document of its own, so every option of the search is the one of the text around it. What a table in the box is told apart by is not replaced.
fn box_replacements(doc: &FlowDocument, query: &str, text: &str, case_sensitive: bool, whole_words: bool, wildcards: bool) -> Vec<(FlowPos, usize, usize, String)> {
    let view = crate::flow_layout::MarkupView::default();
    let mut out = Vec::new();
    for (id, _) in paragraphs(&view, doc, SearchScope::All) {
        for (at, body) in flow_command::paragraph(doc, id).map(flow_command::searched_text_boxes).unwrap_or_default() {
            let whole = body.text();
            let (mut lines, mut starts, mut next) = (FlowDocument::default(), Vec::new(), 0);
            for (i, line) in whole.split('\n').enumerate() {
                let runs = if line.is_empty() { Vec::new() } else { vec![ibis_doc_model::FlowRun::new(ibis_doc_model::FlowRunKind::Text(line.into()), Default::default())] };
                lines.body.push(Block::Paragraph(ibis_doc_model::FlowParagraph { id: i as u32 + 1, runs, ..Default::default() }));
                starts.push(next);
                next += line.chars().count() + 1;
            }
            let place = |p: FlowPos| starts[p.para as usize - 1] + p.offset;
            for (a, b) in find_all_with_options(&view, &lines, query, case_sensitive, whole_words, wildcards, SearchScope::All, None, None) {
                let new = replacement_for(&view, &lines, (a, b), query, text, case_sensitive, wildcards);
                let (start, end) = (place(a), place(b));
                if body.keeps_table_rows(start, end - start, &new) {
                    out.push((at, start, end - start, new));
                }
            }
        }
    }
    out
}

/// What goes in the place of the match `a..b`: `text`, its special characters and what was found (`^&`, the groups of wildcards) written out.
fn replacement_for(view: &crate::flow_layout::MarkupView, doc: &FlowDocument, (a, b): (FlowPos, FlowPos), query: &str, text: &str, case_sensitive: bool, wildcards: bool) -> String {
    if wildcards {
        return expand_replacement_for_match(view, doc, a, b, query, text, case_sensitive);
    }
    let raw = special_characters(text);
    if raw.contains("^&") { raw.replace("^&", &matched_text(view, doc, a, b)) } else { raw }
}

/// マッチ範囲の一致テキストを取得する。
fn matched_text(view: &crate::flow_layout::MarkupView, doc: &FlowDocument, a: FlowPos, b: FlowPos) -> String {
    if a.para == b.para {
        if let Some(p) = flow_command::paragraph(doc, a.para) {
            let chars = super::editing::searched_chars(view, p);
            return chars
                .iter()
                .filter(|(off, _)| *off >= a.offset && *off < b.offset)
                .map(|(_, c)| *c)
                .collect();
        }
    } else if let Some(p) = flow_command::paragraph(doc, a.para) {
        let chars = super::editing::searched_chars(view, p);
        let mut out: String = chars.into_iter().filter(|(off, _)| *off >= a.offset).map(|(_, c)| c).collect();
        out.push('\n');
        return out;
    }
    String::new()
}

#[ibis_office_macros::editor_ext(Find)]
impl BaseEditor {
    /// Search for `query`: the matches, the first one after the caret shown.
    pub(crate) fn find_text(&mut self, query: &str, cx: &mut Context<Self>) -> usize {
        let Some(doc) = self.flow().cloned() else { return 0 };
        let (case_sensitive, whole_words, wildcards, direction, scope, mut selection_range, find_format) = self
            .doc_state()
            .and_then(|s| s.find.as_ref())
            .map(|s| (s.match_case, s.whole_word, s.wildcards, s.direction, s.scope, s.selection_range, s.find_format.clone()))
            .unwrap_or((false, false, false, SearchDirection::All, SearchScope::All, None, FindFormatting::default()));
        if scope == SearchScope::Selection && selection_range.is_none() {
            if let Some(sel) = self.ordered_selection().filter(|(a, b)| a != b) {
                selection_range = Some(sel);
                if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
                    state.selection_range = Some(sel);
                }
            }
        }
        let matches = find_all_with_options(&self.resources.markup_view, &doc, query, case_sensitive, whole_words, wildcards, scope, selection_range, Some(&find_format));
        if doc.track_changes && matches.iter().any(|(a, b)| a.para != b.para) {
            self.status = Some(crate::shell::i18n::text("docx.find.replacing-across-multiple").into());
            cx.notify();
            return 0;
        }
        let count = matches.len();
        // Typing on in the field keeps the search where the last match began
        // (not after it, which would skip a match with every letter).
        let shown = self.doc_state().and_then(|s| s.find.as_ref()).and_then(|f| f.current.and_then(|i| f.matches.get(i).copied()));
        if let Some((a, b)) = shown
            && (self.text_selection() == Some((a, b)) || self.text_selection() == Some((b, a)))
        {
            self.set_caret(a, false, cx);
        }
        if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
            state.matches = matches;
            state.current = None;
            state.last_query = query.to_string();
        }
        if count > 0 {
            let forward = direction != SearchDirection::Up;
            self.find_next(forward, cx);
        }
        count
    }

    pub(crate) fn find_direction(&self) -> SearchDirection {
        self.doc_state().and_then(|s| s.find.as_ref()).map_or(SearchDirection::All, |f| f.direction)
    }

    pub(crate) fn find_scope(&self) -> SearchScope {
        self.doc_state().and_then(|s| s.find.as_ref()).map_or(SearchScope::All, |f| f.scope)
    }

    pub(crate) fn set_find_direction(&mut self, direction: SearchDirection, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.direction = direction;
        cx.notify();
    }

    pub(crate) fn set_find_scope(&mut self, scope: SearchScope, cx: &mut Context<Self>) {
        let selection_range = if scope == SearchScope::Selection {
            self.ordered_selection().filter(|(a, b)| a != b)
        } else {
            None
        };
        if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
            state.scope = scope;
            state.selection_range = selection_range;
        }
        let query = self.doc_state().and_then(|s| s.find.as_ref()).map(|f| f.query.read(cx).value().to_string()).unwrap_or_default();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn set_find_case_sensitive(&mut self, checked: bool, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.match_case = checked;
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn set_find_whole_words(&mut self, checked: bool, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.whole_word = checked;
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn set_find_wildcards(&mut self, checked: bool, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.wildcards = checked;
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn find_next_in_direction(&mut self, cx: &mut Context<Self>) {
        let forward = self.find_direction() != SearchDirection::Up;
        self.find_next(forward, cx);
    }

    /// Show the next (or previous) match, going round the document or honoring search direction.
    pub(crate) fn find_next(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state().and_then(|s| s.find.as_ref()) else { return };
        let n = state.matches.len();
        if n == 0 {
            return;
        }
        let is_current_match = match state.current {
            Some(curr) => state.matches.get(curr).is_some_and(|&(a, b)| {
                self.text_selection() == Some((a, b)) || self.text_selection() == Some((b, a))
            }),
            None => false,
        };
        let current_index = if is_current_match { state.current } else { None };
        let i = match current_index {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None => {
                let caret = self.doc_state().and_then(|s| s.caret);
                if let Some(caret) = caret && let Some(doc) = self.flow() {
                    let paras_order: Vec<u32> = paragraphs(&self.resources.markup_view, doc, SearchScope::All).into_iter().map(|(id, _)| id).collect();
                    if forward {
                        state
                            .matches
                            .iter()
                            .position(|&(from, _)| pos_cmp(&paras_order, from, caret) != std::cmp::Ordering::Less)
                            .unwrap_or(0)
                    } else {
                        state
                            .matches
                            .iter()
                            .rposition(|&(_, to)| pos_cmp(&paras_order, to, caret) != std::cmp::Ordering::Greater)
                            .unwrap_or(n - 1)
                    }
                } else if forward {
                    0
                } else {
                    n - 1
                }
            }
        };
        let (a, b) = state.matches[i];
        if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
            state.current = Some(i);
        }
        self.set_caret(a, false, cx);
        self.set_caret(b, true, cx);
        self.scroll_to_caret(cx);
    }

    /// The commands replacing the match `a`..`b` with `text`, in its first
    /// character's formatting (or applying `replace_format` if specified).
    pub(super) fn replacement_commands(
        view: &crate::flow_layout::MarkupView,
        doc: &FlowDocument,
        a: FlowPos,
        b: FlowPos,
        text: &str,
        replace_format: Option<&ReplaceFormatting>,
    ) -> (Vec<FlowCommand>, FlowPos) {
        let paragraph = flow_command::paragraph(doc, a.para);
        let mut format = paragraph.map(|p| {
            let (format, char_style, _) = super::editing::visible_format_at(view, p, a.offset + 1);
            InsertFormat { format, char_style }
        });
        if let Some(fmt) = replace_format {
            if let Some(ref mut f) = format {
                if let Some(bold) = fmt.bold { f.format.bold = Some(bold); }
                if let Some(italic) = fmt.italic { f.format.italic = Some(italic); }
                if let Some(underline) = fmt.underline { f.format.underline = Some(underline); }
                if let Some(strike) = fmt.strike { f.format.strike = Some(strike); }
                if let Some(color) = fmt.color { f.format.color = Some(color); }
                if let Some(highlight) = fmt.highlight { f.format.highlight = Some(highlight); }
            }
        }

        let mut commands = Vec::new();
        let mut insert = a;

        let has_fmt = replace_format.is_some_and(|f| !f.is_empty());

        if text.is_empty() && has_fmt {
            // 書式のみ置換 (テキスト削除は行わず、指定書式を既存の一致範囲に適用)
            let fmt = replace_format.unwrap();
            if a.para == b.para && a.offset < b.offset {
                if let Some(bold) = fmt.bold {
                    commands.push(FlowCommand::SetRunFormat { from: a, to: b, change: RunChange::Bold(bold) });
                }
                if let Some(italic) = fmt.italic {
                    commands.push(FlowCommand::SetRunFormat { from: a, to: b, change: RunChange::Italic(italic) });
                }
                if let Some(underline) = fmt.underline {
                    commands.push(FlowCommand::SetRunFormat { from: a, to: b, change: RunChange::Underline(underline) });
                }
                if let Some(strike) = fmt.strike {
                    commands.push(FlowCommand::SetRunFormat { from: a, to: b, change: RunChange::Strikethrough(strike) });
                }
                if let Some(color) = fmt.color {
                    commands.push(FlowCommand::SetRunFormat { from: a, to: b, change: RunChange::Color(color) });
                }
                if let Some(highlight) = fmt.highlight {
                    commands.push(FlowCommand::SetRunFormat { from: a, to: b, change: RunChange::Highlight(highlight) });
                }
            }
            if let Some(align) = fmt.align {
                commands.push(FlowCommand::SetParagraphFormat { first: a.para, last: a.para, change: ParaChange::Alignment(align) });
            }
            if let Some(ref style) = fmt.style {
                let resolved = resolve_style_id(doc, style);
                commands.push(FlowCommand::SetParagraphFormat { first: a.para, last: a.para, change: ParaChange::Style(Some(resolved)) });
            }
            return (commands, a);
        }

        if a.para != b.para {
            // Through the paragraph's mark (`^p`): the paragraphs joined.
            commands.push(FlowCommand::Delete { from: a, to: b });
            if !text.is_empty() { commands.push(FlowCommand::InsertText { at: insert, text: text.to_string(), format }); }
        } else if doc.track_changes {
            insert = super::editing::after_tracked_delete(doc, a, b);
            let who = super::comments::comment_author();
            commands.push(FlowCommand::TrackDelete { from: a, to: b, author: who.author.clone(), date: who.date.clone() });
            if !text.is_empty() {
                commands.push(FlowCommand::InsertText { at: insert, text: text.to_string(), format });
                commands.push(FlowCommand::MarkRevision { from: insert, to: FlowPos::new(insert.para, insert.offset + text.chars().count()),
                    revision: Some(ibis_doc_model::Revision { kind: ibis_doc_model::RevisionKind::Insert, author: who.author, date: who.date, also: None }) });
            }
        } else {
            if view.showing_markup() {
                commands.push(FlowCommand::Delete { from: a, to: b });
            } else if let Some(p) = paragraph {
                commands.extend(super::editing::visible_delete_commands(view, p, a.offset, b.offset));
            }
            if !text.is_empty() { commands.push(FlowCommand::InsertText { at: insert, text: text.to_string(), format }); }
        }

        // As one command: the text goes where the deleted one was, not into a content control that ends there (K0348).
        if !text.is_empty() {
            commands = vec![FlowCommand::Many(commands)];
        }

        // What replaces the text of a link stays in it, as in Word (K0348).
        if a.para == b.para
            && !text.is_empty()
            && !text.contains(['\n', '\r'])
            && let Some(link) = paragraph.and_then(|p| p.link_of(a.offset, b.offset))
        {
            commands.push(FlowCommand::SetLink { from: insert, to: FlowPos::new(insert.para, insert.offset + text.chars().count()), link: Some(link) });
        }

        // テキスト置換後の追加書式適用
        if let Some(fmt) = replace_format {
            let count = text.chars().count();
            if count > 0 {
                let end = FlowPos::new(insert.para, insert.offset + count);
                if let Some(bold) = fmt.bold {
                    commands.push(FlowCommand::SetRunFormat { from: insert, to: end, change: RunChange::Bold(bold) });
                }
                if let Some(italic) = fmt.italic {
                    commands.push(FlowCommand::SetRunFormat { from: insert, to: end, change: RunChange::Italic(italic) });
                }
                if let Some(underline) = fmt.underline {
                    commands.push(FlowCommand::SetRunFormat { from: insert, to: end, change: RunChange::Underline(underline) });
                }
                if let Some(strike) = fmt.strike {
                    commands.push(FlowCommand::SetRunFormat { from: insert, to: end, change: RunChange::Strikethrough(strike) });
                }
                if let Some(color) = fmt.color {
                    commands.push(FlowCommand::SetRunFormat { from: insert, to: end, change: RunChange::Color(color) });
                }
                if let Some(highlight) = fmt.highlight {
                    commands.push(FlowCommand::SetRunFormat { from: insert, to: end, change: RunChange::Highlight(highlight) });
                }
            }
            if let Some(align) = fmt.align {
                commands.push(FlowCommand::SetParagraphFormat { first: insert.para, last: insert.para, change: ParaChange::Alignment(align) });
            }
            if let Some(ref style) = fmt.style {
                let resolved = resolve_style_id(doc, style);
                commands.push(FlowCommand::SetParagraphFormat { first: insert.para, last: insert.para, change: ParaChange::Style(Some(resolved)) });
            }
        }

        (commands, insert)
    }

    /// Replace the match shown with `text`, then show the next.
    pub(crate) fn replace_current(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state().and_then(|s| s.find.as_ref()) else { return };
        let Some((a, b)) = state.current.and_then(|i| state.matches.get(i).copied()) else { return };
        let query = {
            let input_val = state.query.read(cx).value();
            if input_val.is_empty() {
                state.last_query.clone()
            } else {
                input_val.to_string()
            }
        };
        let wildcards = state.wildcards;
        let case_sensitive = state.match_case;
        let whole_words = state.whole_word;
        let scope = state.scope;
        let selection_range = state.selection_range;
        let find_format = state.find_format.clone();
        let replace_format = state.replace_format.clone();
        let Some(doc) = self.flow().cloned() else { return };
        if !find_all_with_options(&self.resources.markup_view, &doc, &query, case_sensitive, whole_words, wildcards, scope, selection_range, Some(&find_format)).contains(&(a, b)) {
            self.find_text(&query, cx);
            self.status = Some(crate::shell::i18n::text("docx.find.search-results-have-changed-check").into());
            cx.notify();
            return;
        }
        let effective_text = replacement_for(&self.resources.markup_view, &doc, (a, b), &query, text, case_sensitive, wildcards);
        if doc.track_changes && (effective_text.contains(['\n', '\r']) || a.para != b.para) {
            self.status = Some(crate::shell::i18n::text("docx.find.replacing-across-multiple").into());
            cx.notify();
            return;
        }
        let (commands, at) = Self::replacement_commands(&self.resources.markup_view, &doc, a, b, &effective_text, Some(&replace_format));
        let match_char_count = if a.para == b.para { b.offset.saturating_sub(a.offset) } else { 0 };
        let rep_char_count = if effective_text.is_empty() && !replace_format.is_empty() {
            match_char_count
        } else {
            effective_text.chars().count()
        };
        if self.run_flow(commands, cx) {
            if scope == SearchScope::Selection {
                if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
                    if let Some((_, ref mut sel_end)) = state.selection_range {
                        if sel_end.para == at.para && rep_char_count != match_char_count {
                            sel_end.offset = (sel_end.offset as isize + rep_char_count as isize - match_char_count as isize).max(0) as usize;
                        }
                    }
                }
            }
            self.set_caret(FlowPos::new(at.para, at.offset + rep_char_count), false, cx);
            self.find_text(&query, cx);
        }
    }

    /// Replace every match of `query` with `text`, as one step of undo; the
    /// number replaced.
    // limit-ok: sized by data already in memory (the document's own lengths), not by a number read from a file
    pub fn replace_all(&mut self, query: &str, text: &str, cx: &mut Context<Self>) -> usize {
        let Some(doc) = self.flow().cloned() else { return 0 };
        let (wildcards, case_sensitive, whole_words, scope, selection_range, find_format, replace_format) = self
            .doc_state()
            .and_then(|s| s.find.as_ref())
            .map(|s| (s.wildcards, s.match_case, s.whole_word, s.scope, s.selection_range, s.find_format.clone(), s.replace_format.clone()))
            .unwrap_or((false, false, false, SearchScope::All, None, FindFormatting::default(), ReplaceFormatting::default()));
        let matches = find_all_with_options(&self.resources.markup_view, &doc, query, case_sensitive, whole_words, wildcards, scope, selection_range, Some(&find_format));
        // The text boxes of the whole document (K0369). Not when a format is looked for or given: the text of a box has its own formats.
        let in_boxes = if scope == SearchScope::All && find_format.is_empty() && replace_format.is_empty() { box_replacements(&doc, query, text, case_sensitive, whole_words, wildcards) } else { Vec::new() };
        let boxes_left = doc.track_changes && !in_boxes.is_empty();
        if boxes_left {
            // A change in a text box cannot be recorded yet: it is left as it is, and said.
            self.show_toast(crate::shell::i18n::text("docx.find.text-boxes-not-recorded"), cx);
        }
        let in_boxes = if boxes_left { Vec::new() } else { in_boxes };
        if matches.is_empty() && in_boxes.is_empty() { return 0; }

        let mut replacements: Vec<(FlowPos, FlowPos, String)> = Vec::with_capacity(matches.len());
        for &(a, b) in &matches {
            let rep = replacement_for(&self.resources.markup_view, &doc, (a, b), query, text, case_sensitive, wildcards);
            if doc.track_changes && rep.contains(['\n', '\r']) {
                self.status = Some(crate::shell::i18n::text("docx.find.replacing-across-multiple").into());
                cx.notify();
                return 0;
            }
            replacements.push((a, b, rep));
        }

        let count = matches.len() + in_boxes.len();
        // From the last, so the earlier positions stay where they are; the text boxes before the text they are anchored in.
        let mut commands: Vec<FlowCommand> = in_boxes.into_iter().rev().flat_map(|(at, start, remove, insert)| flow_command::replacement_in_text_box(at, start, remove, insert)).collect();
        for (a, b, rep) in replacements.into_iter().rev() {
            commands.extend(Self::replacement_commands(&self.resources.markup_view, &doc, a, b, &rep, Some(&replace_format)).0);
        }
        if count > 0 && !self.run_flow(commands, cx) { return 0; }
        if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
            state.matches.clear();
            state.current = None;
        }
        count
    }

    pub(crate) fn find_format(&self) -> Option<&FindFormatting> {
        self.doc_state().and_then(|s| s.find.as_ref()).map(|f| &f.find_format)
    }

    #[allow(dead_code)]
    pub(crate) fn replace_format(&self) -> Option<&ReplaceFormatting> {
        self.doc_state().and_then(|s| s.find.as_ref()).map(|f| &f.replace_format)
    }

    pub(crate) fn set_find_format(&mut self, fmt: FindFormatting, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format = fmt;
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn set_replace_format(&mut self, fmt: ReplaceFormatting, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format = fmt;
        cx.notify();
    }

    pub(crate) fn clear_find_format(&mut self, cx: &mut Context<Self>) {
        self.set_find_format(FindFormatting::default(), cx);
    }

    pub(crate) fn clear_replace_format(&mut self, cx: &mut Context<Self>) {
        self.set_replace_format(ReplaceFormatting::default(), cx);
    }

    pub(crate) fn toggle_find_format_bold(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format.bold = match state.find_format.bold {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn toggle_find_format_italic(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format.italic = match state.find_format.italic {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn toggle_find_format_underline(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format.underline = match state.find_format.underline {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn toggle_find_format_strike(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format.strike = match state.find_format.strike {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    #[allow(dead_code)]
    pub(crate) fn set_find_format_style(&mut self, style: Option<String>, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format.style = style;
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    #[allow(dead_code)]
    pub(crate) fn set_find_format_color(&mut self, color: Option<Rgb>, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.find_format.color = color;
        let query = state.query.read(cx).value().to_string();
        self.find_text(&query, cx);
        cx.notify();
    }

    pub(crate) fn toggle_replace_format_bold(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format.bold = match state.replace_format.bold {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        cx.notify();
    }

    pub(crate) fn toggle_replace_format_italic(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format.italic = match state.replace_format.italic {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        cx.notify();
    }

    pub(crate) fn toggle_replace_format_underline(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format.underline = match state.replace_format.underline {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        cx.notify();
    }

    pub(crate) fn toggle_replace_format_strike(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format.strike = match state.replace_format.strike {
            None => Some(true),
            Some(true) => Some(false),
            Some(false) => None,
        };
        cx.notify();
    }

    #[allow(dead_code)]
    pub(crate) fn set_replace_format_style(&mut self, style: Option<String>, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format.style = style;
        cx.notify();
    }

    #[allow(dead_code)]
    pub(crate) fn set_replace_format_color(&mut self, color: Option<Rgb>, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) else { return };
        state.replace_format.color = color;
        cx.notify();
    }

    /// 編集 > 検索と置換…: the panel in the sidebar, its field focused.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find_as(false, window, cx);
    }

    /// The panel on its find row (`replace` false: 検索と置換, Ctrl+F) or its replace row (true: `OpenReplace`, Ctrl+H).
    pub fn open_find_as(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find_with(true, window, cx);
        if let Some(f) = self.doc_state_mut().and_then(|s| s.find.as_mut()) { f.replace_mode = replace; }
        cx.notify();
    }

    /// ⌘G / F3 and ⇧⌘G / ⇧F3: the next / previous match. With the panel closed they open it
    /// and search for the text last typed there.
    pub(crate) fn find_shortcut(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.doc_state().is_some_and(|s| s.find.is_none()) {
            let query = self.last_find_query.clone();
            self.open_find_with(false, window, cx);
            if query.is_empty() {
                return;
            }
            if let Some(input) = self.doc_state().and_then(|s| s.find.as_ref()).map(|f| f.query.clone()) {
                input.update(cx, |q, cx| q.set_value(query.clone(), window, cx));
            }
            self.find_text(&query, cx);
        }
        if forward {
            self.find_next_in_direction(cx);
        } else {
            self.find_next(false, cx);
        }
    }

    /// `selection_to_query`: the selected text (one line) goes into the field, as in Word's ⌘F.
    fn open_find_with(&mut self, selection_to_query: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let prefill = Some(self.selected_text()).filter(|t| selection_to_query && !t.is_empty() && !t.contains('\n'));
        if self.doc_state().is_some_and(|s| s.find.is_none()) {
            let fields = crate::shell::find_fields::FindFields::new("_shell.find-what", "_shell.replace-with", FIND_HOOKS, window, cx);
            let initial_selection = self.ordered_selection().filter(|(a, b)| a != b);
            if let Some(state) = self.doc_state_mut() {
                state.link = None;
                state.find = Some(FindState {
                    fields,
                    matches: Vec::new(),
                    current: None,
                    wildcards: false,
                    direction: SearchDirection::All,
                    scope: SearchScope::All,
                    selection_range: initial_selection,
                    last_query: String::new(),
                    find_format: FindFormatting::default(),
                    replace_format: ReplaceFormatting::default(),
                    format_section_open: false,
                });
            }
        } else if let Some(sel) = self.ordered_selection().filter(|(a, b)| a != b) {
            if let Some(state) = self.doc_state_mut().and_then(|s| s.find.as_mut()) {
                state.selection_range = Some(sel);
            }
        }
        if let Some(state) = self.doc_state_mut() {
            state.link = None;
            state.style_edit = None;
            state.font_edit = None;
            state.color_edit = None;
            state.paragraph_edit = None;
            state.picture_edit = None;
            state.table_size = None;
            state.comments = None;
            state.helper.go_to = None;
        }
        self.promote_right_pane("find_panel");
        if let Some(query) = self.doc_state().and_then(|s| s.find.as_ref()).map(|f| f.query.clone()) {
            if let Some(text) = prefill {
                query.update(cx, |q, cx| q.set_value(text.clone(), window, cx));
                self.last_find_query = text.clone();
                self.find_text(&text, cx);
            }
            query.update(cx, |q, cx| { q.focus(window, cx); q.select_all(window, cx); });
        }
        cx.notify();
    }

    /// The panel's body.
    pub fn find_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.doc_state()?.find.as_ref()?;
        self.render_find_panel(cx)
    }

    #[inline(never)]
    fn render_find_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let state = self.doc_state()?.find.as_ref()?;
        let (query, replacement) = (state.query.clone(), state.replacement.clone());
        let case_sensitive = state.match_case;
        let whole_words = state.whole_word;
        let wildcards = state.wildcards;
        let direction = state.direction;
        let scope = state.scope;
        let find_fmt = state.find_format.clone();
        let rep_fmt = state.replace_format.clone();
        let fmt_open = state.format_section_open;
        let replace_mode = state.replace_mode;
        let has_selection = state.selection_range.is_some_and(|(a, b)| a != b);
        let status: SharedString = match (state.matches.len(), state.current) {
            (0, _) if query.read(cx).value().is_empty() && find_fmt.is_empty() => "".into(),
            (0, _) if scope == SearchScope::Selection && !has_selection => crate::shell::i18n::text("docx.find.no-selection"),
            (0, _) => crate::shell::i18n::text("docx.find.not-found"),
            (n, Some(i)) => crate::shell::i18n::format("docx.find.i-n", &[("i", &(i + 1)), ("n", &n)]).into(),
            (n, None) => crate::shell::i18n::plural("docx.find.n-results", Some(n as u64), &[]).into(),
        };
        let next_forward = direction != SearchDirection::Up;
        let dir_button = |dir:SearchDirection,label_key:&'static str| {
            crate::shell::chrome::segment_control::SegmentItem::label(SharedString::from(format!("find-dir-{dir:?}")),crate::shell::i18n::text(label_key),direction==dir)
                .on_click(cx.listener(move |e,_,_,cx|e.set_find_direction(dir,cx)))
        };
        let scope_button = |scope_value:SearchScope,label_key:&'static str| {
            crate::shell::chrome::radio_button(SharedString::from(format!("find-scope-{scope_value:?}")),scope==scope_value,false,crate::shell::i18n::text(label_key),cx.listener(move |e,_,_,cx|e.set_find_scope(scope_value,cx)))
        };
        // ui-row-ok: the search box of the find pane (the text looked for; the pane's title says what it is)
        let mut query_section = v_flex().gap_1().child(crate::shell::chrome::text_field(&query).full_width().select_on_focus());
        if !find_fmt.is_empty() {
            let desc: SharedString = find_fmt.description().into();
            query_section = query_section.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .text_sm()
                    .child(
                        div()
                            .text_color(rgb(0x5f6368))
                            .child(crate::shell::i18n::format("{label}: {desc}", &[
                                ("label", &crate::shell::i18n::text("docx.find.format.find-active")),
                                ("desc", &desc),
                            ])),
                    )
                    .child(
                        crate::shell::chrome::destructive_button("clear-find-format",cx)
                            .small()
                            .label(crate::shell::i18n::text("docx.find.format.clear"))
                            .on_click(cx.listener(|this, _, _, cx| this.clear_find_format(cx))),
                    ),
            );
        }

        // ui-row-ok: the replacement box of the pane, under its own heading (the same box as the search box above)
        let mut rep_section = v_flex().gap_1().child(crate::shell::chrome::text_field(&replacement).full_width().select_on_focus());
        if !rep_fmt.is_empty() {
            let desc: SharedString = rep_fmt.description().into();
            rep_section = rep_section.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .text_sm()
                    .child(
                        div()
                            .text_color(rgb(0x5f6368))
                            .child(crate::shell::i18n::format("{label}: {desc}", &[
                                ("label", &crate::shell::i18n::text("docx.find.format.replace-active")),
                                ("desc", &desc),
                            ])),
                    )
                    .child(
                        crate::shell::chrome::destructive_button("clear-replace-format",cx)
                            .small()
                            .label(crate::shell::i18n::text("docx.find.format.clear"))
                            .on_click(cx.listener(|this, _, _, cx| this.clear_replace_format(cx))),
                    ),
            );
        }

        let common_options=v_flex().gap_1()
            .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("find-case-sensitive",crate::shell::i18n::text("_shell.match-case"),case_sensitive,false,cx.listener(move |e,_,_,cx|e.set_find_case_sensitive(!case_sensitive,cx)))]))
            .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("find-whole-words",crate::shell::i18n::text("docx.find.find-whole-words-only"),whole_words,false,cx.listener(move |e,_,_,cx|e.set_find_whole_words(!whole_words,cx)))]))
            .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("find-wildcards",crate::shell::i18n::text("docx.find.use-wildcards"),wildcards,false,cx.listener(move |e,_,_,cx|e.set_find_wildcards(!wildcards,cx)))]));
        let mut body = v_flex()
            .gap_2()
            .px(px(18.))
            .py(px(8.))
            .p_0().child(crate::shell::chrome::radio_group_row("", vec![(crate::shell::chrome::radio_button("find-mode-search", !replace_mode, false, crate::shell::i18n::text("_shell.find"), cx.listener(|this, _, _, cx| {
                    if let Some(f) = this.doc_state_mut().and_then(|s| s.find.as_mut()) { f.replace_mode = false; } cx.notify();
                }))).into_any_element(), (crate::shell::chrome::radio_button("find-mode-replace", replace_mode, false, crate::shell::i18n::text("_shell.replace"), cx.listener(|this, _, _, cx| {
                    if let Some(f) = this.doc_state_mut().and_then(|s| s.find.as_mut()) { f.replace_mode = true; } cx.notify();
                }))).into_any_element()]))
            .child(query_section)
            .when(replace_mode, |d| d.child(rep_section)).child(common_options)
            .child(crate::shell::chrome::keep_field_focus(
                h_flex().gap_1().flex_wrap()
                    .child(crate::shell::chrome::find_nav_button("find-previous", crate::shell::chrome::FindNav::Previous).on_click(cx.listener(|this, _, _, cx| this.find_next(false, cx))))
                    .child(crate::shell::chrome::find_nav_button("find-next", crate::shell::chrome::FindNav::Next).when(replace_mode, |b| b.tooltip(crate::shell::i18n::text("docx.find.replace-next"))).on_click(cx.listener(move |e,_,_,cx|{
                        if replace_mode {let value=e.doc_state().and_then(|s|s.find.as_ref()).map(|f|f.replacement.read(cx).value().to_string()).unwrap_or_default();e.replace_current(&value,cx);}
                        e.find_next(next_forward,cx);
                    })))
                    .when(replace_mode,|d|d.child(crate::shell::chrome::action_button("replace-all").label(crate::shell::i18n::text("docx.find.dir.all")).on_click(cx.listener(|e,_,_,cx|{let Some(f)=e.doc_state().and_then(|s|s.find.as_ref())else{return;};let(q,t)=(f.query.read(cx).value().to_string(),f.replacement.read(cx).value().to_string());e.replace_all(&q,&t,cx);})))),
            ))
            .child(div().text_sm().child(status))
            ;

        if fmt_open {
            let fmt_btn = |id: &'static str, label_key: &'static str, state_opt: Option<bool>, on_click: Box<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>) + Send + Sync>| {
                let label_text = match state_opt {
                    Some(true) => crate::shell::i18n::text(label_key),
                    Some(false) => SharedString::from(crate::shell::i18n::format("_docx.label-clear", &[("label", &crate::shell::i18n::text(label_key).to_string())])),
                    None => crate::shell::i18n::text(label_key),
                };
                let btn = crate::shell::chrome::action_button(id).small().label(label_text).on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));
                if state_opt == Some(true) {
                    btn.primary()
                } else {
                    btn.ghost()
                }
            };

            let find_fmt_controls = v_flex()
                .gap_1()
                .child(div().text_sm().child(crate::shell::i18n::text("docx.find.format.find-label")))
                .child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(fmt_btn("find-fmt-bold", "docx.find.format.bold", find_fmt.bold, Box::new(|this, cx| this.toggle_find_format_bold(cx))))
                        .child(fmt_btn("find-fmt-italic", "docx.find.format.italic", find_fmt.italic, Box::new(|this, cx| this.toggle_find_format_italic(cx))))
                        .child(fmt_btn("find-fmt-underline", "docx.find.format.underline", find_fmt.underline, Box::new(|this, cx| this.toggle_find_format_underline(cx))))
                        .child(fmt_btn("find-fmt-strike", "docx.find.format.strike", find_fmt.strike, Box::new(|this, cx| this.toggle_find_format_strike(cx))))
                        .child(
                            crate::shell::chrome::destructive_button("find-fmt-clear",cx)
                                .small()
                                .label(crate::shell::i18n::text("docx.find.format.clear"))
                                .on_click(cx.listener(|this, _, _, cx| this.clear_find_format(cx))),
                        ),
                );

            let rep_fmt_controls = v_flex()
                .gap_1()
                .child(div().text_sm().child(crate::shell::i18n::text("docx.find.format.replace-label")))
                .child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(fmt_btn("rep-fmt-bold", "docx.find.format.bold", rep_fmt.bold, Box::new(|this, cx| this.toggle_replace_format_bold(cx))))
                        .child(fmt_btn("rep-fmt-italic", "docx.find.format.italic", rep_fmt.italic, Box::new(|this, cx| this.toggle_replace_format_italic(cx))))
                        .child(fmt_btn("rep-fmt-underline", "docx.find.format.underline", rep_fmt.underline, Box::new(|this, cx| this.toggle_replace_format_underline(cx))))
                        .child(fmt_btn("rep-fmt-strike", "docx.find.format.strike", rep_fmt.strike, Box::new(|this, cx| this.toggle_replace_format_strike(cx))))
                        .child(
                            crate::shell::chrome::destructive_button("rep-fmt-clear",cx)
                                .small()
                                .label(crate::shell::i18n::text("docx.find.format.clear"))
                                .on_click(cx.listener(|this, _, _, cx| this.clear_replace_format(cx))),
                        ),
                );

            body = body
                .child(find_fmt_controls)
                .when(replace_mode, |d| d.child(rep_fmt_controls));
        }

        body = body
            .child(
                crate::shell::chrome::SegmentControlRow::new(crate::shell::chrome::segment_control::Mode::Intrinsic)
                    .label(crate::shell::i18n::text("docx.find.direction"))
                    .child(dir_button(SearchDirection::All, "docx.find.dir.all"))
                    .child(dir_button(SearchDirection::Down, "docx.find.dir.down"))
                    .child(dir_button(SearchDirection::Up, "docx.find.dir.up")),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_sm().child(crate::shell::i18n::text("docx.find.scope")))
                    .child(crate::shell::chrome::radio_group_row("", [
                        scope_button(SearchScope::All, "docx.find.scope.all"),
                        scope_button(SearchScope::Main, "docx.find.scope.main"),
                        scope_button(SearchScope::HeaderFooter, "docx.find.scope.headers-footers"),
                        scope_button(SearchScope::Notes, "docx.find.scope.notes"),
                        scope_button(SearchScope::Comments, "docx.find.scope.comments"),
                        scope_button(SearchScope::Selection, "docx.find.scope.selection"),
                    ])),
            )
;
        // The keys of the document's find also work with the focus in the panel's fields.
        let body = body
            .key_context(FIND_PANEL_CONTEXT)
            .on_action(cx.listener(|this, _: &super::editing::OpenFind, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::find::OpenReplace, window, cx| this.open_find_as(true, window, cx)))
            .on_action(cx.listener(|this, _: &super::editing::FindNext, window, cx| this.find_shortcut(true, window, cx)))
            .on_action(cx.listener(|this, _: &super::editing::FindPrevious, window, cx| this.find_shortcut(false, window, cx)));
        Some(SidebarPanel { title: crate::shell::i18n::text("_shell.find-and-replace"), body: body.into_any_element() })
    }
}

#[cfg(test)]
mod k0121_find_tests {
    use super::{find_all_with_options, SearchScope};
    use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowRun, FlowRunKind};

    fn text_of(hex: &str) -> String {
        hex.split(' ').map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap()).collect()
    }

    fn hex_of(s: &str) -> String {
        s.chars().map(|c| format!("{:X}", c as u32)).collect::<Vec<_>>().join(" ")
    }

    /// K0121 C01, C04, C05: what Word 365 finds and replaces in a text of character clusters (`data/k0121_word_find.tsv`, made by `scripts/corpus/word_find_truth_win.ps1`): a match
    /// begins and ends at a cluster boundary (an IVS' base alone, a base without its mark, a skin tone's base, a family's member, a keycap's digit are not found), a flag's
    /// regional indicators are not a cluster for it, and a composed character and its decomposition are not the same text.
    #[test]
    fn word_finds_whole_clusters_only() {
        let data = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/k0121_word_find.tsv")).unwrap();
        let mut diffs = Vec::new();
        let mut total = 0;
        for line in data.lines().skip(1) {
            let f: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
            if f.len() < 4 {
                continue;
            }
            total += 1;
            let (text, search) = (text_of(f[0].trim_start_matches('\u{feff}')), text_of(f[1]));
            let mut p = FlowParagraph { id: 1, ..FlowParagraph::default() };
            p.runs.push(FlowRun { kind: FlowRunKind::Text(text.clone()), ..FlowRun::default() });
            let mut doc = FlowDocument::default();
            doc.body.push(Block::Paragraph(p));
            let view = crate::flow_layout::MarkupView::default();
            let found = find_all_with_options(&view, &doc, &search, true, false, false, SearchScope::All, None, None);
            // Replace every match with X, last first.
            let mut chars: Vec<char> = text.chars().collect();
            for (a, b) in found.iter().rev() {
                chars.splice(a.offset..b.offset, std::iter::once('X'));
            }
            let after = hex_of(&chars.iter().collect::<String>());
            let want = (f[2].parse::<usize>().unwrap(), f[3].trim());
            if (found.len(), after.as_str()) != want {
                diffs.push(format!("{} / {}: Word {} matches -> {}, ours {} -> {}", f[0], f[1], want.0, want.1, found.len(), after));
            }
        }
        assert!(diffs.is_empty(), "{} of {total} rows differ from Word:\n{}", diffs.len(), diffs.join("\n"));
    }
}
