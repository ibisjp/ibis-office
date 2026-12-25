// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Obsidian callouts (`> [!kind][+|-][ title]` with multi-block bodies and nesting)
//! and YAML front matter `x-ibis-blocks` custom kind definitions (GitHub #286).
//!
//! Persistence across both `.md -> .md` and `.md -> .docx -> .md` uses standard OOXML:
//! - Paragraph styles (`MarkdownCallout*`) carry visual tone styling (left accent border,
//!   tinted shading, indent, bold accent title text) and block-level callout nesting depth.
//! - Title paragraphs carry a bookmark (`_ibis_callout_<id>`) linking to structured callout
//!   header entries stored in `docProps/custom.xml` (`_ibis_md_callouts`), so `[!` markers
//!   never appear in paragraph text while kind casing, fold sign (`+`/`-`), blank line after
//!   title, list-item continuation, and implicit vs. explicit title state survive `.docx`
//!   round-trips and in-document editing (Enter / clone / title edit / Undo).

use std::collections::HashMap;

use ibis_doc_model::{
    Block, BorderStyle, CustomProperty, CustomPropertyValue, EMU_PER_POINT, FlowBorder,
    FlowDocument, FlowParagraph, FlowStyle, ParaFormat, Rgb, RunFormat, StyleKind,
};

/// Custom document property name storing verbatim Markdown YAML front matter (`docProps/custom.xml`).
pub(super) const FRONTMATTER_CUSTOM_PROP: &str = "_ibis_md_frontmatter";

/// Custom document property name storing callout header metadata (`docProps/custom.xml`).
pub(super) const CALLOUTS_CUSTOM_PROP: &str = "_ibis_md_callouts";

/// Bookmark prefix placed on each callout title paragraph (`_ibis_callout_<id>`).
pub(super) const CALLOUT_BOOKMARK_PREFIX: &str = "_ibis_callout_";

/// Maximum callout nesting depth (guards against pathological deeply nested quotes).
pub(super) const MAX_CALLOUT_DEPTH: u8 = 16;

/// Maximum `x-ibis-blocks` definitions accepted from a single front matter block.
const MAX_CUSTOM_KINDS: usize = 512;

/// One of the five callout colour tones (matching GitHub Alerts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum CalloutTone {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl CalloutTone {
    pub(super) fn from_name_ci(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "note" => Some(Self::Note),
            "tip" => Some(Self::Tip),
            "important" => Some(Self::Important),
            "warning" => Some(Self::Warning),
            "caution" => Some(Self::Caution),
            _ => None,
        }
    }

    pub(super) fn accent(self) -> Rgb {
        match self {
            Self::Note => Rgb(0x0969DA),
            Self::Tip => Rgb(0x1A7F37),
            Self::Important => Rgb(0x8250DF),
            Self::Warning => Rgb(0x9A6700),
            Self::Caution => Rgb(0xCF222E),
        }
    }

    pub(super) fn bg(self) -> Rgb {
        match self {
            Self::Note => Rgb(0xEDF5FF),
            Self::Tip => Rgb(0xEEFAF2),
            Self::Important => Rgb(0xF6F0FF),
            Self::Warning => Rgb(0xFFF8E6),
            Self::Caution => Rgb(0xFFECEB),
        }
    }

    pub(super) fn slug(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
        }
    }

    pub(super) fn left_border(self) -> FlowBorder {
        FlowBorder {
            width: 635 * 18,
            color: self.accent(),
            style: BorderStyle::Single,
            space: 8 * EMU_PER_POINT,
            art: None,
            auto: false,
            theme: None,
        }
    }
}

/// A custom callout kind definition parsed from YAML front matter `x-ibis-blocks`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CalloutDef {
    pub title: Option<String>,
    pub tone: Option<CalloutTone>,
}

/// Parsed Obsidian / GitHub callout opening line (`[!kind][+|-][ title]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParsedCalloutHeader<'a> {
    pub kind: &'a str,
    pub fold: Option<char>,
    pub explicit_title: Option<&'a str>,
}

/// Metadata persisted per callout title paragraph in `_ibis_md_callouts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CalloutMeta {
    pub id: u32,
    pub depth: u8,
    pub kind: String,
    pub fold: Option<char>,
    pub blank_after_title: bool,
    pub list_continue: Option<(u8, bool)>,
    /// `Some(default_shown_title)` when no title was written in Markdown (`> [!kind]`).
    /// `None` when an explicit title was written (`> [!kind] My Title`).
    pub implicit_title: Option<String>,
}

/// Built-in Obsidian callout kinds and aliases (27 names, ASCII case-insensitive).
/// Per Q5, `x-ibis-blocks` applies only to custom kinds and never overrides built-ins.
pub(super) fn builtin_obsidian_tone(kind_lower: &str) -> Option<CalloutTone> {
    match kind_lower {
        "note" | "abstract" | "summary" | "tldr" | "info" | "todo" | "quote" | "cite" => {
            Some(CalloutTone::Note)
        }
        "tip" | "hint" | "success" | "check" | "done" => Some(CalloutTone::Tip),
        "important" | "example" => Some(CalloutTone::Important),
        "question" | "help" | "faq" | "warning" | "attention" => Some(CalloutTone::Warning),
        "caution" | "failure" | "fail" | "missing" | "danger" | "error" | "bug" => {
            Some(CalloutTone::Caution)
        }
        _ => None,
    }
}

/// Resolve the display tone and implicit title (when no explicit title was written) for `raw_kind`.
pub(super) fn resolve_kind_look<'a>(
    raw_kind: &'a str,
    custom_defs: &'a HashMap<String, CalloutDef>,
) -> (CalloutTone, &'a str) {
    let lower = raw_kind.to_ascii_lowercase();
    if let Some(tone) = builtin_obsidian_tone(&lower) {
        return (tone, raw_kind);
    }
    if let Some(def) = custom_defs.get(&lower) {
        let tone = def.tone.unwrap_or(CalloutTone::Note);
        let title = def.title.as_deref().unwrap_or(raw_kind);
        return (tone, title);
    }
    (CalloutTone::Note, raw_kind)
}

/// Parse an Obsidian / GitHub callout header line (after stripping the leading `>` marker).
///
/// Rules (T01, T02, T05, T06):
/// - Must start with `[!` (escaped `\[!` or mid-line text is rejected).
/// - `kind` starts with an ASCII letter `[A-Za-z]` followed by `[A-Za-z0-9_-]*`.
/// - Optional single fold sign `+` or `-` immediately after `]`.
/// - Either end of line or ASCII whitespace followed by an optional explicit title.
pub(super) fn parse_callout_header(line: &str) -> Option<ParsedCalloutHeader<'_>> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let kind = &rest[..close];
    let mut chars = kind.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let after = &rest[close + 1..];
    let (fold, after) = if let Some(r) = after.strip_prefix('+') {
        (Some('+'), r)
    } else if let Some(r) = after.strip_prefix('-') {
        (Some('-'), r)
    } else {
        (None, after)
    };
    if after.is_empty() {
        return Some(ParsedCalloutHeader {
            kind,
            fold,
            explicit_title: None,
        });
    }
    if !after.starts_with([' ', '\t']) {
        return None;
    }
    let title = after.trim();
    Some(ParsedCalloutHeader {
        kind,
        fold,
        explicit_title: (!title.is_empty()).then_some(title),
    })
}

// ============================================================================
// Style IDs & Style Creation
// ============================================================================

fn depth_suffix(depth: u8) -> String {
    if depth <= 1 {
        String::new()
    } else {
        format!("D{depth}")
    }
}

fn list_indent_suffix(list_indent_level: Option<u8>) -> String {
    match list_indent_level {
        Some(lvl) => format!("L{lvl}"),
        None => String::new(),
    }
}

pub(super) fn title_style_id(tone: CalloutTone, depth: u8, list_level: Option<u8>) -> String {
    format!(
        "MarkdownCalloutTitle{}{}{}",
        tone.slug(),
        list_indent_suffix(list_level),
        depth_suffix(depth)
    )
}

pub(super) fn body_style_id(tone: CalloutTone, depth: u8, list_level: Option<u8>) -> String {
    format!(
        "MarkdownCalloutBody{}{}{}",
        tone.slug(),
        list_indent_suffix(list_level),
        depth_suffix(depth)
    )
}

pub(super) fn list_style_id(
    tone: CalloutTone,
    depth: u8,
    loose: bool,
    list_level: Option<u8>,
) -> String {
    let loose_tag = if loose { "Loose" } else { "" };
    format!(
        "MarkdownCalloutList{}{}{}{}",
        tone.slug(),
        loose_tag,
        list_indent_suffix(list_level),
        depth_suffix(depth)
    )
}

pub(super) fn heading_style_id(
    heading_level: u8,
    tone: CalloutTone,
    depth: u8,
    list_level: Option<u8>,
) -> String {
    format!(
        "MarkdownCalloutH{}{}{}{}",
        heading_level,
        tone.slug(),
        list_indent_suffix(list_level),
        depth_suffix(depth)
    )
}

pub(super) fn code_style_id(depth: u8) -> String {
    format!("MarkdownCalloutCode{}", depth_suffix(depth))
}

pub(super) fn quote_style_id(depth: u8) -> String {
    format!("MarkdownCalloutQuote{}", depth_suffix(depth))
}

pub(super) fn table_cell_style_id(depth: u8) -> String {
    format!("MarkdownCalloutTableCell{}", depth_suffix(depth))
}

pub(super) fn table_header_cell_style_id(depth: u8) -> String {
    format!("MarkdownCalloutTableHeaderCell{}", depth_suffix(depth))
}

pub(super) fn list_continue_style_id(
    tone: CalloutTone,
    depth: u8,
    inner_level: u8,
    loose: bool,
) -> String {
    let loose_tag = if loose { "Loose" } else { "" };
    format!(
        "MarkdownCalloutCont{}{}{}{}",
        inner_level,
        tone.slug(),
        loose_tag,
        depth_suffix(depth)
    )
}

/// Extract the callout nesting depth encoded in a `MarkdownCallout*` style ID (0 if not a callout style).
pub(super) fn callout_depth_of_style_id(style_id: &str) -> u8 {
    let Some(rest) = style_id.strip_prefix("MarkdownCallout") else {
        return 0;
    };
    if let Some(pos) = rest.rfind('D') {
        let digits = &rest[pos + 1..];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(d) = digits.parse::<u8>() {
                return d.max(1);
            }
        }
    }
    1
}

/// Extract the heading level (1..=6) if `style_id` is a `MarkdownCalloutH<1-6>...` style.
pub(super) fn callout_heading_level_of_style_id(style_id: &str) -> Option<u8> {
    let rest = style_id.strip_prefix("MarkdownCalloutH")?;
    let b = *rest.as_bytes().first()?;
    if (b'1'..=b'6').contains(&b) {
        Some(b - b'0')
    } else {
        None
    }
}

pub(super) fn is_callout_loose_style_id(style_id: &str) -> bool {
    style_id.starts_with("MarkdownCallout") && style_id.contains("Loose")
}

pub(super) fn is_callout_list_continue_style_id(style_id: &str) -> bool {
    style_id.starts_with("MarkdownCalloutCont")
}

/// Determine the callout nesting depth of a block (0 if outside any callout).
pub(super) fn callout_depth_of_block(block: &Block) -> u8 {
    match block {
        Block::Paragraph(p) => p
            .style
            .as_deref()
            .map(callout_depth_of_style_id)
            .unwrap_or(0),
        Block::Table(t) => t
            .rows
            .first()
            .and_then(|r| r.cells.first())
            .and_then(|c| c.blocks.first())
            .and_then(|b| match b {
                Block::Paragraph(p) => p.style.as_deref().map(callout_depth_of_style_id),
                _ => None,
            })
            .unwrap_or(0),
    }
}

/// Extract the callout bookmark ID (`_ibis_callout_<id>`) from a paragraph, if present.
pub(super) fn callout_bookmark_id(p: &FlowParagraph) -> Option<u32> {
    p.bookmarks.iter().find_map(|b| {
        b.strip_prefix(CALLOUT_BOOKMARK_PREFIX)
            .and_then(|s| s.parse::<u32>().ok())
    })
}

pub(super) fn make_callout_style(
    name: String,
    based_on: Option<String>,
    next: Option<String>,
    para: ParaFormat,
    run: RunFormat,
) -> FlowStyle {
    FlowStyle {
        name,
        kind: StyleKind::Paragraph,
        based_on,
        next,
        quick: false,
        ui_priority: Some(99),
        auto_update: false,
        conditional: Vec::new(),
        num_id: None,
        para,
        run,
    }
}

// ============================================================================
// Custom Document Property Persistence (Front Matter + Callout Metadata)
// ============================================================================

pub(super) fn set_custom_text_prop(doc: &mut FlowDocument, name: &str, value: String) {
    if let Some(existing) = doc.properties.custom.iter_mut().find(|p| p.name == name) {
        existing.value = CustomPropertyValue::Text(value);
    } else {
        doc.properties.custom.push(CustomProperty {
            name: name.to_string(),
            value: CustomPropertyValue::Text(value),
        });
    }
}

pub(super) fn get_custom_text_prop<'a>(doc: &'a FlowDocument, name: &str) -> Option<&'a str> {
    doc.properties.custom.iter().find_map(|p| {
        if p.name == name {
            if let CustomPropertyValue::Text(s) = &p.value {
                return Some(s.as_str());
            }
        }
        None
    })
}

fn escape_field(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape_field(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub(super) fn encode_callout_metas(metas: &[CalloutMeta]) -> String {
    let mut lines = Vec::with_capacity(metas.len());
    for m in metas {
        let fold = match m.fold {
            Some('+') => "+",
            Some('-') => "-",
            _ => "",
        };
        let blank = if m.blank_after_title { "1" } else { "0" };
        let lc = match m.list_continue {
            Some((lvl, loose)) => format!("{lvl}:{}", if loose { 1 } else { 0 }),
            None => String::new(),
        };
        let (has_imp, imp_text) = match &m.implicit_title {
            Some(t) => ("1", escape_field(t)),
            // Non-empty sentinel so XML `.trim()` on `<vt:lpwstr>` never strips the final tab.
            None => ("0", "-".to_string()),
        };
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            m.id,
            m.depth,
            escape_field(&m.kind),
            fold,
            blank,
            lc,
            has_imp,
            imp_text
        ));
    }
    lines.join("\n")
}

pub(super) fn decode_callout_metas(doc: &FlowDocument) -> HashMap<u32, CalloutMeta> {
    let mut map = HashMap::new();
    let Some(raw) = get_custom_text_prop(doc, CALLOUTS_CUSTOM_PROP) else {
        return map;
    };
    for line in raw.lines() {
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 8 {
            continue;
        }
        let Ok(id) = parts[0].parse::<u32>() else {
            continue;
        };
        let Ok(depth) = parts[1].parse::<u8>() else {
            continue;
        };
        let kind = unescape_field(parts[2]);
        let fold = match parts[3] {
            "+" => Some('+'),
            "-" => Some('-'),
            _ => None,
        };
        let blank_after_title = parts[4] == "1";
        let list_continue = if parts[5].is_empty() {
            None
        } else {
            parts[5].split_once(':').and_then(|(l, loose)| {
                Some((l.parse::<u8>().ok()?, loose == "1"))
            })
        };
        let implicit_title = if parts[6] == "1" {
            Some(unescape_field(parts[7]))
        } else {
            None
        };
        map.insert(
            id,
            CalloutMeta {
                id,
                depth: depth.max(1),
                kind,
                fold,
                blank_after_title,
                list_continue,
                implicit_title,
            },
        );
    }
    map
}

// ============================================================================
// Pure-Rust YAML Subset Parser for `x-ibis-blocks` (R11–R15, T17–T22)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
enum YamlVal {
    Scalar(String),
    Seq,
    Map(Vec<(String, YamlVal)>),
}

/// Parse `x-ibis-blocks` from raw YAML front matter text.
///
/// Always returns a valid (possibly empty) map keyed by ASCII-lowercased kind name.
/// Any malformed YAML or non-mapping top-level value yields an empty map without error (R15, T20).
pub(super) fn parse_x_ibis_blocks(fm: &str) -> HashMap<String, CalloutDef> {
    let lines: Vec<&str> = fm.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        let indent = leading_spaces(raw);
        if indent == 0 {
            if let Some((key, rest)) = split_yaml_key_val(trimmed) {
                let key_clean = unquote_yaml_key(key);
                if key_clean == "x-ibis-blocks" {
                    let rest_no_comment = strip_inline_comment(rest).trim();
                    let val = if !rest_no_comment.is_empty() {
                        // Value starts on the same line (flow mapping, scalar, or flow sequence).
                        if rest_no_comment.starts_with('{') || rest_no_comment.starts_with('[') {
                            // Collect any continuation lines that are indented (multi-line flow).
                            let mut combined = rest_no_comment.to_string();
                            let mut j = i + 1;
                            while j < lines.len() {
                                let l = lines[j];
                                if !l.trim().is_empty() && leading_spaces(l) == 0 {
                                    break;
                                }
                                combined.push('\n');
                                combined.push_str(l);
                                j += 1;
                            }
                            parse_flow_value(&combined)
                        } else {
                            // Top-level scalar (e.g. `x-ibis-blocks: must`) -> not a mapping (T20).
                            None
                        }
                    } else {
                        // Block-style children indented under `x-ibis-blocks:`.
                        let mut block_lines = Vec::new();
                        let mut j = i + 1;
                        while j < lines.len() {
                            let l = lines[j];
                            if !l.trim().is_empty() && !l.trim().starts_with('#') && leading_spaces(l) == 0 {
                                break;
                            }
                            block_lines.push(l);
                            j += 1;
                        }
                        parse_block_mapping(&block_lines)
                    };
                    return extract_defs(val);
                }
            }
        }
        i += 1;
    }
    HashMap::new()
}

fn extract_defs(val: Option<YamlVal>) -> HashMap<String, CalloutDef> {
    let mut out = HashMap::new();
    let Some(YamlVal::Map(entries)) = val else {
        return out;
    };
    for (kind, entry) in entries.into_iter().take(MAX_CUSTOM_KINDS) {
        let kind_lower = kind.trim().to_ascii_lowercase();
        if kind_lower.is_empty() {
            continue;
        }
        let YamlVal::Map(fields) = entry else {
            // Non-mapping entry (e.g. `must: 文字列`) is ignored (T20).
            continue;
        };
        let mut def = CalloutDef::default();
        for (k, v) in fields {
            match k.trim().to_ascii_lowercase().as_str() {
                "title" => {
                    if let YamlVal::Scalar(s) = v {
                        let t = s.trim();
                        if !t.is_empty() {
                            def.title = Some(t.to_string());
                        }
                    }
                }
                "tone" => {
                    if let YamlVal::Scalar(s) = v {
                        def.tone = CalloutTone::from_name_ci(&s);
                    }
                }
                _ => {}
            }
        }
        out.insert(kind_lower, def);
    }
    out
}

fn leading_spaces(s: &str) -> usize {
    s.bytes().take_while(|&b| b == b' ' || b == b'\t').count()
}

fn strip_inline_comment(s: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_ws = true;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            prev_ws = false;
        } else if in_double {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                prev_ws = false;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
            prev_ws = false;
        } else {
            match b {
                b'\'' => {
                    in_single = true;
                    prev_ws = false;
                }
                b'"' => {
                    in_double = true;
                    prev_ws = false;
                }
                b'#' if prev_ws => return &s[..i],
                b' ' | b'\t' => prev_ws = true,
                _ => prev_ws = false,
            }
        }
        i += 1;
    }
    s
}

/// Split `key: value` outside quotes (requiring `:` followed by whitespace or end-of-line).
fn split_yaml_key_val(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
        } else if in_double {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
        } else {
            match b {
                b'\'' => in_single = true,
                b'"' => in_double = true,
                b':' => {
                    let next = bytes.get(i + 1).copied();
                    if next.is_none() || matches!(next, Some(b' ' | b'\t')) {
                        return Some((&line[..i], line.get(i + 1..).unwrap_or("")));
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn unquote_yaml_key(s: &str) -> String {
    let s = s.trim();
    parse_scalar_str(s).unwrap_or_else(|| s.to_string())
}

fn parse_scalar_str(s: &str) -> Option<String> {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix('\'') {
        let inner = inner.strip_suffix('\'')?;
        return Some(inner.replace("''", "'"));
    }
    if let Some(inner) = s.strip_prefix('"') {
        let inner = inner.strip_suffix('"')?;
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            } else {
                out.push(c);
            }
        }
        return Some(out);
    }
    Some(s.to_string())
}

fn parse_block_mapping(lines: &[&str]) -> Option<YamlVal> {
    // Find base indentation of the first non-empty non-comment line.
    let mut idx = 0;
    while idx < lines.len() {
        let t = lines[idx].trim();
        if !t.is_empty() && !t.starts_with('#') {
            break;
        }
        idx += 1;
    }
    if idx >= lines.len() {
        return None;
    }
    let base_indent = leading_spaces(lines[idx]);
    // A YAML sequence (`- item`) is not a mapping (T20).
    let first_trimmed = lines[idx].trim();
    if first_trimmed == "-" || first_trimmed.starts_with("- ") || first_trimmed.starts_with("-\t") {
        return Some(YamlVal::Seq);
    }

    let mut entries = Vec::new();
    while idx < lines.len() {
        let raw = lines[idx];
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            idx += 1;
            continue;
        }
        let ind = leading_spaces(raw);
        if ind < base_indent {
            break;
        }
        if ind > base_indent {
            // Unexpected extra indentation in block mapping -> malformed YAML.
            return None;
        }
        let (k, rest) = split_yaml_key_val(trimmed)?;
        let key = unquote_yaml_key(k);
        let rest_clean = strip_inline_comment(rest).trim();
        if rest_clean.is_empty() {
            // Collect nested indented block lines.
            let start = idx + 1;
            let mut end = start;
            while end < lines.len() {
                let l = lines[end];
                let lt = l.trim();
                if !lt.is_empty() && !lt.starts_with('#') && leading_spaces(l) <= base_indent {
                    break;
                }
                end += 1;
            }
            if let Some(child_val) = parse_block_mapping(&lines[start..end]) {
                entries.push((key, child_val));
            }
            idx = end;
        } else if rest_clean.starts_with('{') || rest_clean.starts_with('[') {
            // Inline flow value (possibly continuing onto indented lines).
            let mut combined = rest_clean.to_string();
            let mut end = idx + 1;
            while end < lines.len() {
                let l = lines[end];
                let lt = l.trim();
                if !lt.is_empty() && !lt.starts_with('#') && leading_spaces(l) <= base_indent {
                    break;
                }
                combined.push('\n');
                combined.push_str(l);
                end += 1;
            }
            let val = parse_flow_value(&combined)?;
            entries.push((key, val));
            idx = end;
        } else {
            let scalar = parse_scalar_str(rest_clean)?;
            entries.push((key, YamlVal::Scalar(scalar)));
            idx += 1;
        }
    }
    Some(YamlVal::Map(entries))
}

struct FlowParser<'a> {
    src: &'a str,
    pos: usize,
    depth: usize,
}

fn parse_flow_value(src: &str) -> Option<YamlVal> {
    let mut p = FlowParser { src, pos: 0, depth: 0 };
    p.skip_ws_and_comments();
    let val = p.parse_value()?;
    p.skip_ws_and_comments();
    if p.pos != p.src.len() {
        return None;
    }
    Some(val)
}

impl<'a> FlowParser<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn peek(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn skip_ws_and_comments(&mut self) {
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() {
            match bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                b'#' => {
                    while self.pos < bytes.len() && bytes[self.pos] != b'\n' {
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn parse_value(&mut self) -> Option<YamlVal> {
        if self.depth >= 16 {
            return None;
        }
        self.skip_ws_and_comments();
        match self.peek()? {
            b'{' => self.parse_flow_map(),
            b'[' => self.parse_flow_seq(),
            b'\'' => self.parse_single_quoted().map(YamlVal::Scalar),
            b'"' => self.parse_double_quoted().map(YamlVal::Scalar),
            _ => self.parse_plain_scalar(false).map(YamlVal::Scalar),
        }
    }

    fn parse_flow_map(&mut self) -> Option<YamlVal> {
        self.depth += 1;
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                self.depth -= 1;
                return Some(YamlVal::Map(entries));
            }
            let key = match self.peek()? {
                b'\'' => self.parse_single_quoted()?,
                b'"' => self.parse_double_quoted()?,
                _ => self.parse_plain_scalar(true)?,
            };
            self.skip_ws_and_comments();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            self.skip_ws_and_comments();
            let val = if matches!(self.peek(), Some(b',' | b'}')) {
                YamlVal::Scalar(String::new())
            } else {
                self.parse_value()?
            };
            entries.push((key, val));
            self.skip_ws_and_comments();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    continue;
                }
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Some(YamlVal::Map(entries));
                }
                _ => return None,
            }
        }
    }

    fn parse_flow_seq(&mut self) -> Option<YamlVal> {
        self.depth += 1;
        self.pos += 1; // '['
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b']') {
                self.pos += 1;
                self.depth -= 1;
                return Some(YamlVal::Seq);
            }
            let _ = self.parse_value()?;
            self.skip_ws_and_comments();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    continue;
                }
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Some(YamlVal::Seq);
                }
                _ => return None,
            }
        }
    }

    fn parse_single_quoted(&mut self) -> Option<String> {
        self.pos += 1; // opening '\''
        let mut out = String::new();
        while self.pos < self.src.len() {
            let ch = self.rest().chars().next()?;
            self.pos += ch.len_utf8();
            if ch == '\'' {
                if self.peek() == Some(b'\'') {
                    self.pos += 1;
                    out.push('\'');
                } else {
                    return Some(out);
                }
            } else {
                out.push(ch);
            }
        }
        None
    }

    fn parse_double_quoted(&mut self) -> Option<String> {
        self.pos += 1; // opening '"'
        let mut out = String::new();
        while self.pos < self.src.len() {
            let ch = self.rest().chars().next()?;
            self.pos += ch.len_utf8();
            if ch == '"' {
                return Some(out);
            }
            if ch == '\\' {
                let esc = self.rest().chars().next()?;
                self.pos += esc.len_utf8();
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        None
    }

    fn parse_plain_scalar(&mut self, stop_at_colon: bool) -> Option<String> {
        let start = self.pos;
        let bytes = self.src.as_bytes();
        while self.pos < bytes.len() {
            let b = bytes[self.pos];
            if matches!(b, b',' | b'}' | b']' | b'{' | b'[' | b'\n' | b'\r') {
                break;
            }
            if stop_at_colon && b == b':' {
                let next = bytes.get(self.pos + 1).copied();
                if next.is_none() || matches!(next, Some(b' ' | b'\t' | b',' | b'}' | b']' | b'\n' | b'\r')) {
                    break;
                }
            }
            if b == b'#' && self.pos > start && matches!(bytes[self.pos - 1], b' ' | b'\t') {
                break;
            }
            self.pos += 1;
        }
        let s = self.src[start..self.pos].trim();
        if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        }
    }
}
