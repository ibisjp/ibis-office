// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! HTML tags inside Markdown documents (K0188 R5 / R6 / R7):
//! - Strict CommonMark 0.31.2 §6.6 tag scanner (`parse_html_tag`) so non-tags (`a < b`, `1<2`, `x <3`,
//!   `<33>`, `<https://...>`, `<user@example.com>`) are never mistaken for HTML tags.
//! - Effectful inline HTML tags: `<a href>`, `<br>`/`<br/>`/`<br />`/`<BR>`, `<nobr>`, `<img>`
//!   (local relative, `data:image/...;base64,...`, and external HTTP(S) auto-fetch via shared `eml_fetch`),
//!   `<b>`/`<strong>`, `<i>`/`<em>`, `<u>`.
//! - Effectful HTML `<table>` (`<tr>`/`<th>`/`<td>`/`<thead>`/`<tbody>`/`<tfoot>`/`<caption>`/`<colgroup>`/`<col>`)
//!   with `colspan` / `rowspan` grid placement, DoS clamping, and verbatim/surgical `.md` roundtrip via `HtmlTableOrigin`.
//! - Unknown/structural HTML tags (`<span>`, `<div>`, `<font>`, `<center>`, `<details>`, `<summary>`, `<p>`, `<foo-bar>`, etc.)
//!   preserved as hidden raw runs (`w:vanish`) so tags never leak visually while `.md` → `.md` roundtrip stays lossless.

use std::collections::HashMap;
use std::sync::Arc;

use ibis_doc_model::{
    Block, BorderStyle, Comment, Emu, FlowAlign, FlowBorder, FlowCell, FlowParagraph, FlowRow,
    FlowRun, FlowRunKind, FlowRunStyle, FlowTable, HtmlTableCellOrigin, HtmlTableOrigin, Link,
    Media, ParaFormat, Rgb, RunFormat, TableLook, TableStyleRef, VerticalMerge,
};

use super::{EMU_PER_INCH, EMU_PER_MM, EMU_PER_PT, ParseContext, parse_inlines, serialize_runs_with_sink};

/// Style ID used on HTML `<table>` elements so they still serialize back as HTML `<table>` even after a `.docx` roundtrip
/// (e.g. `commonmark_roundtrip.rs` Examples 149 & 160) while keeping ordinary GFM/Word tables unchanged.
pub(super) const HTML_TABLE_STYLE_ID: &str = "MarkdownHtmlTable";

/// Muted gray color used for Markdown broken/failed `<img>` fallback `alt` text (re-exported via `ibis_formats::markdown::IMG_FALLBACK_COLOR`).
pub const IMG_FALLBACK_COLOR: Rgb = Rgb(0x6B7280);

/// Maximum HTML table rows parsed from Markdown (`lint-limits`).
pub(super) const MAX_HTML_TABLE_ROWS: usize = 2_000;
/// Maximum HTML table grid columns (`lint-limits`).
pub(super) const MAX_HTML_TABLE_COLS: usize = 100;
/// Maximum `colspan` / `rowspan` span accepted per cell (`lint-limits`).
pub(super) const MAX_HTML_CELL_SPAN: usize = 100;
/// Maximum nested `<table>` depth scanned before clamping (`lint-limits`).
pub(super) const MAX_HTML_TABLE_DEPTH: usize = 32;
/// Maximum external HTTP(S) images registered per Markdown document (`lint-limits`).
pub(super) const MAX_MD_EXTERNAL_RESOURCES: usize = 128;

/// A single parsed HTML open, close, or self-closing tag (CommonMark 0.31.2 §6.6).
#[derive(Clone, Debug)]
pub(super) struct HtmlTag<'a> {
    /// Total byte length consumed from the input slice.
    pub len: usize,
    /// ASCII-lowercased tag name (e.g. `"a"`, `"br"`, `"strong"`, `"foo-bar"`).
    pub name: String,
    pub is_closing: bool,
    pub is_self_closing: bool,
    /// Decoded `(lowercase_attr_name, decoded_value)` pairs.
    pub attrs: Vec<(String, String)>,
    /// Exact original source slice `&input[..len]`.
    pub raw: &'a str,
}

impl<'a> HtmlTag<'a> {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// Parse one HTML tag at the start of `text` following CommonMark 0.31.2 §6.6 open/close tag rules.
/// Returns `None` for non-tags (`a < b`, `<33>`, `<__>`, `< a>`, `</a href="x">`, autolinks `<https://...>`,
/// `<user@example.com>`, comments `<!--`, declarations `<!`, processing instructions `<?`).
pub(super) fn parse_html_tag(text: &str) -> Option<HtmlTag<'_>> {
    let bytes = text.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'<' {
        return None;
    }
    let mut pos = 1usize;
    let is_closing = if bytes[pos] == b'/' {
        pos += 1;
        true
    } else {
        false
    };
    // Tag name must begin with an ASCII letter.
    if pos >= bytes.len() || !bytes[pos].is_ascii_alphabetic() {
        return None;
    }
    let name_start = pos;
    pos += 1;
    while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'-') {
        pos += 1;
    }
    let name = text[name_start..pos].to_ascii_lowercase();

    if is_closing {
        // CommonMark closing tag: `</tagname [whitespace] >` (no attributes allowed).
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'>' {
            let len = pos + 1;
            return Some(HtmlTag {
                len,
                name,
                is_closing: true,
                is_self_closing: false,
                attrs: Vec::new(),
                raw: &text[..len],
            });
        }
        return None;
    }

    // Open tag: after tag name, must see whitespace, `/`, or `>` (rejects `<https://...>` and `<a@b>`).
    let mut attrs = Vec::new();
    loop {
        let ws_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let had_ws = pos > ws_start;
        if pos >= bytes.len() {
            return None;
        }
        if bytes[pos] == b'>' {
            let len = pos + 1;
            return Some(HtmlTag {
                len,
                name,
                is_closing: false,
                is_self_closing: false,
                attrs,
                raw: &text[..len],
            });
        }
        if bytes[pos] == b'/' {
            if pos + 1 < bytes.len() && bytes[pos + 1] == b'>' {
                let len = pos + 2;
                return Some(HtmlTag {
                    len,
                    name,
                    is_closing: false,
                    is_self_closing: true,
                    attrs,
                    raw: &text[..len],
                });
            }
            return None;
        }
        // An attribute MUST be separated by at least one whitespace character (CommonMark §6.6, Example 622).
        if !had_ws {
            return None;
        }
        // Attribute name: `[A-Za-z_:][A-Za-z0-9_.:-]*`
        if !(bytes[pos].is_ascii_alphabetic() || bytes[pos] == b'_' || bytes[pos] == b':') {
            return None;
        }
        let attr_start = pos;
        pos += 1;
        while pos < bytes.len()
            && (bytes[pos].is_ascii_alphanumeric()
                || matches!(bytes[pos], b'_' | b'.' | b':' | b'-'))
        {
            pos += 1;
        }
        let attr_name = text[attr_start..pos].to_ascii_lowercase();

        // Optional `= value`
        let save = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let attr_value = if pos < bytes.len() && bytes[pos] == b'=' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos >= bytes.len() {
                return None;
            }
            match bytes[pos] {
                q @ (b'"' | b'\'') => {
                    pos += 1;
                    let val_start = pos;
                    while pos < bytes.len() && bytes[pos] != q {
                        pos += 1;
                    }
                    if pos >= bytes.len() {
                        return None;
                    }
                    let val = decode_html_entities(&text[val_start..pos]);
                    pos += 1;
                    val
                }
                _ => {
                    let val_start = pos;
                    while pos < bytes.len()
                        && !bytes[pos].is_ascii_whitespace()
                        && !matches!(bytes[pos], b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')
                    {
                        pos += 1;
                    }
                    if pos == val_start {
                        return None;
                    }
                    decode_html_entities(&text[val_start..pos])
                }
            }
        } else {
            pos = save;
            String::new()
        };
        attrs.push((attr_name, attr_value));
    }
}

/// Decode common HTML character references (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#...;`, `&#x...;`).
pub(super) fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    // limit-ok: bounded by the in-memory input slice `s`
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some((decoded, len)) = decode_entity_at_start(after) {
            out.push(decoded);
            rest = &after[len..];
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Decode one HTML character entity at the start of `s`, returning `(char, byte_len)`.
pub(super) fn decode_entity_at_start(s: &str) -> Option<(char, usize)> {
    let after = s.strip_prefix('&')?;
    let semi = after.find(';')?;
    if semi == 0 || semi > 12 {
        return None;
    }
    let name = &after[..semi];
    let ch = match name {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{00A0}',
        _ if name.starts_with('#') => {
            let num = &name[1..];
            let cp = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                num.parse::<u32>().ok()?
            };
            if cp == 0 {
                return None;
            }
            char::from_u32(cp)?
        }
        _ => return None,
    };
    Some((ch, semi + 2))
}

/// Parse an HTML `<a href="...">` value into a safe [`Link`], rejecting active schemes
/// (`javascript:`, `vbscript:`, `data:`) so clicking never executes or opens them (K0188 R5-1 / T03).
pub(super) fn parse_safe_href(href: &str) -> Option<Link> {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(anchor) = trimmed.strip_prefix('#') {
        return Some(Link::Anchor(super::anchors::link_target(anchor)));
    }
    // Check scheme after stripping ASCII control/whitespace (matches browser URL parsing defense).
    let cleaned: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_control() && !c.is_whitespace())
        .collect();
    let lower = cleaned.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return Some(Link::Url(trimmed.to_string()));
    }
    if lower.starts_with("javascript:") // host-lint-allow: rejecting dangerous javascript: scheme (K0188 R5-1)
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
    {
        return None;
    }
    // Reject any other explicit `scheme:` (e.g. `blob:`, `about:`) while permitting relative links (`page.md`, `./a.html`).
    if let Some(colon) = lower.find(':') {
        let before = &lower[..colon];
        if !before.is_empty() && !before.contains('/') && !before.contains('?') && !before.contains('#') {
            return None;
        }
    }
    Some(Link::Url(trimmed.to_string()))
}

/// Normalize an HTTP(S) or protocol-relative `//...` `<img src>` URL to canonical `http://` or `https://`.
pub(super) fn normalize_external_img_url(src: &str) -> Option<String> {
    let t = src.trim();
    let low = t.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        Some(t.to_string())
    } else if let Some(rest) = t.strip_prefix("//") {
        if rest.is_empty() || rest.starts_with('/') {
            None
        } else {
            Some(format!("https://{rest}"))
        }
    } else {
        None
    }
}

/// Whether `<img src>` uses a disallowed URI scheme (`file:`, `javascript:`, `vbscript:`, `ftp:`, etc.).
pub(super) fn has_disallowed_img_scheme(src: &str) -> bool {
    let t = src.trim();
    let low = t.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("data:") || t.starts_with("//") {
        return false;
    }
    if let Some(colon) = low.find(':') {
        let before = &low[..colon];
        // Note: single ASCII letter drive prefix (`C:\...`, `C:a.png`) is rejected by `load_local_image`
        // (`is_disallowed_local_path_syntax`), keeping scheme rules consistent with RFC 3986.
        if before.len() >= 2
            && before.as_bytes()[0].is_ascii_alphabetic()
            && before.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return true;
        }
    }
    false
}

/// Parse an HTML `<img width="..." height="...">` attribute value into EMU (96 dpi: 1 px = 9525 EMU = 0.75 pt).
pub(super) fn parse_html_img_length(raw: &str) -> Option<Emu> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s.ends_with('%') {
        return None;
    }
    let emu = if let Some(v) = s.strip_suffix("px").and_then(|n| n.trim().parse::<f64>().ok()) {
        (v * 9_525.0).round() as Emu
    } else if let Some(v) = s.strip_suffix("pt").and_then(|n| n.trim().parse::<f64>().ok()) {
        (v * EMU_PER_PT as f64).round() as Emu
    } else if let Some(v) = s.strip_suffix("mm").and_then(|n| n.trim().parse::<f64>().ok()) {
        (v * EMU_PER_MM).round() as Emu
    } else if let Some(v) = s.strip_suffix("cm").and_then(|n| n.trim().parse::<f64>().ok()) {
        (v * 10.0 * EMU_PER_MM).round() as Emu
    } else if let Some(v) = s.strip_suffix("in").and_then(|n| n.trim().parse::<f64>().ok()) {
        (v * EMU_PER_INCH as f64).round() as Emu
    } else if let Ok(v) = s.parse::<f64>() {
        // Unitless HTML `width="120"` / `height="60"` is CSS pixels (96 dpi = 9525 EMU/px = 0.75 pt/px).
        (v * 9_525.0).round() as Emu
    } else {
        return None;
    };
    if emu <= 0 {
        return None;
    }
    Some(emu.clamp(EMU_PER_PT, 2_000 * EMU_PER_PT))
}

/// Tags owned by `guard.rs` / `hidden.rs` that must NEVER be consumed as unknown inline HTML tags.
pub(super) fn is_raw_passthrough_tag(name: &str) -> bool {
    matches!(name, "pre" | "script" | "style" | "textarea")
}

/// Structural block-level wrapper HTML tags (`<div>`, `<details>`, `<center>`, `<p>`, etc.).
pub(super) fn is_html_block_wrapper_tag(name: &str) -> bool {
    matches!(
        name,
        "div"
            | "center"
            | "details"
            | "summary"
            | "p"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "nav"
            | "aside"
            | "main"
            | "figure"
            | "figcaption"
            | "blockquote"
            | "dl"
            | "dt"
            | "dd"
            | "address"
            | "hgroup"
    )
}

/// Whether `line` (trimmed) consists exclusively of one or more valid HTML block-wrapper tags
/// (e.g. `<div class="box">`, `</div>`, `<details>`, `</details>`).
pub(super) fn is_line_only_html_wrapper(line: &str) -> bool {
    let mut rest = line.trim();
    if rest.is_empty() {
        return false;
    }
    let mut found = false;
    while !rest.is_empty() {
        let Some(tag) = parse_html_tag(rest) else {
            return false;
        };
        if !is_html_block_wrapper_tag(&tag.name) {
            return false;
        }
        found = true;
        rest = rest[tag.len..].trim_start();
    }
    found
}

/// Whether a line starts an HTML `<table>` block (not indented by 4+ spaces or a tab).
pub(super) fn starts_html_table(raw_line: &str) -> bool {
    if raw_line.starts_with("    ") || raw_line.starts_with('\t') {
        return false;
    }
    let trimmed = raw_line.trim_start();
    matches!(parse_html_tag(trimmed), Some(tag) if !tag.is_closing && tag.name == "table")
}

/// Escape `<` as `\<` in a visible plain-text run ONLY where `<` begins a valid HTML tag or HTML comment,
/// so literal text decoded from `&lt;div&gt;` or `\<div>` does not turn back into a raw HTML tag on `.md` save.
pub(super) fn escape_literal_html_tags(text: &str) -> String {
    if !text.contains('<') {
        return text.to_string();
    }
    // limit-ok: bounded by the in-memory text run `text`
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0usize;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with('<')
            && (parse_html_tag(rest).is_some() || super::hidden::span_len(rest) > 0)
        {
            out.push('\\');
            out.push('<');
            i += 1;
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Build a hidden `FlowRunKind::LineBreak` (`w:vanish`) used between lines of an HTML block wrapper so
/// it takes 0 visual space on screen/PDF/DOCX (K0192 H3-2) while surviving `.docx` and `.md` roundtrips as `\n`.
pub(super) fn hidden_line_break() -> FlowRun {
    FlowRun {
        kind: FlowRunKind::LineBreak,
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

/// Iterative inline HTML formatting state for `parse_inlines` (K0188 R5-1 / R5-4 / R5-9 / T24–T26).
#[derive(Clone, Debug)]
pub(super) enum HtmlInlineFrame {
    Bold,
    Italic,
    Underline,
    NoBreak,
    Link(Option<Link>),
}

impl HtmlInlineFrame {
    pub fn matches_close(&self, close_name: &str) -> bool {
        match self {
            Self::Bold => matches!(close_name, "b" | "strong"),
            Self::Italic => matches!(close_name, "i" | "em"),
            Self::Underline => close_name == "u",
            Self::NoBreak => close_name == "nobr",
            Self::Link(_) => close_name == "a",
        }
    }
}

/// Compute effective `RunFormat` and `Option<Link>` combining `base_fmt` with active HTML inline frames.
pub(super) fn effective_html_inline(
    base_fmt: &RunFormat,
    stack: &[HtmlInlineFrame],
) -> (RunFormat, Option<Link>) {
    if stack.is_empty() {
        return (base_fmt.clone(), None);
    }
    let mut fmt = base_fmt.clone();
    let mut link: Option<Link> = None;
    for frame in stack {
        match frame {
            HtmlInlineFrame::Bold => fmt.bold = Some(true),
            HtmlInlineFrame::Italic => fmt.italic = Some(true),
            HtmlInlineFrame::Underline => fmt.underline = Some(true),
            HtmlInlineFrame::NoBreak => fmt.no_break = Some(true),
            HtmlInlineFrame::Link(Some(l)) => {
                if fmt.color.is_none() {
                    fmt.color = Some(Rgb(0x0563C1));
                }
                if fmt.underline.is_none() {
                    fmt.underline = Some(true);
                }
                link = Some(l.clone());
            }
            HtmlInlineFrame::Link(None) => {
                // Dangerous-scheme `<a href="javascript:...">`: no link, no link styling.
            }
        }
    }
    (fmt, link)
}

/// Fallback text run for broken / rejected / offline `<img>` tags (`alt` text in muted gray).
pub(super) fn img_fallback_run(alt: &str, base_fmt: &RunFormat, link: Option<Link>) -> Option<FlowRun> {
    if alt.is_empty() {
        return None;
    }
    let mut fmt = base_fmt.clone();
    fmt.color = Some(IMG_FALLBACK_COLOR);
    Some(FlowRun {
        kind: FlowRunKind::Text(alt.to_string()),
        style: FlowRunStyle::default(),
        format: fmt,
        char_style: None,
        link,
        revision: None,
        show_field_code: false,
        field_locked: false,
        control: None,
    })
}

/// State tracked while serializing a paragraph's runs back to Markdown so HTML tags preserved in
/// hidden runs (`w:vanish`) emit verbatim without duplicating Markdown syntax (`**`, `*`, `++`, `[]()`, `"  \n"`).
#[derive(Default)]
pub(super) struct HtmlSerializeState {
    pub suppress_bold: usize,
    pub suppress_italic: usize,
    pub suppress_underline: usize,
    pub suppress_link: usize,
    pub html_block_depth: usize,
    /// When the preceding hidden run ended with `<br>`/`<br/>`/`<br />`/`<BR>`, skip the next `FlowRunKind::LineBreak`.
    pub pending_br: bool,
    /// When the preceding hidden run ended with `<img ...>`, skip the next `Picture` (or matching fallback `alt` text).
    pub pending_img_alt: Option<Option<String>>,
}

impl HtmlSerializeState {
    /// Update suppression counters for every HTML tag contained inside a hidden raw run `raw`,
    /// returning the string to emit (with empty `<a href="..."></a>` pairs removed per K0188 U9).
    pub fn process_hidden_text(&mut self, runs: &[FlowRun], run_idx: usize, raw: &str) -> String {
        // limit-ok: bounded by the in-memory hidden run `raw`
        let mut out = String::with_capacity(raw.len());
        let mut pos = 0usize;
        while pos < raw.len() {
            let rest = &raw[pos..];
            // Comments / `<style>` pass through verbatim without altering HTML tag suppression.
            let hlen = super::hidden::span_len(rest);
            if hlen > 0 {
                out.push_str(&rest[..hlen]);
                pos += hlen;
                continue;
            }
            if let Some(tag) = parse_html_tag(rest) {
                if !tag.is_closing && tag.name == "a" && tag.attr("href").is_some() {
                    // K0188 U9 (T34): if all visible text inside `<a href="...">...</a>` was deleted,
                    // drop BOTH the opening tag and its matching `</a>` so no orphan `</a>` remains.
                    if let Some((close_run_idx, close_byte_end)) = find_empty_anchor_close(runs, run_idx, pos + tag.len) {
                        if close_run_idx == run_idx {
                            pos = close_byte_end;
                            continue;
                        }
                        // Close tag is in a later hidden run: mark it suppressed via `suppress_link`?
                        // Even cleaner: record empty anchor deletion directly by consuming only when we know.
                    }
                }
                self.note_tag(&tag);
                out.push_str(tag.raw);
                pos += tag.len;
                continue;
            }
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            pos += ch.len_utf8();
        }
        out
    }

    pub fn note_tag(&mut self, tag: &HtmlTag<'_>) {
        if tag.is_self_closing {
            if tag.name == "br" {
                self.pending_br = true;
            } else if tag.name == "img" {
                self.pending_img_alt = Some(tag.attr("alt").map(str::to_string));
            }
            return;
        }
        if !tag.is_closing {
            match tag.name.as_str() {
                "b" | "strong" => self.suppress_bold += 1,
                "i" | "em" => self.suppress_italic += 1,
                "u" => self.suppress_underline += 1,
                "a" if tag.attr("href").is_some() => self.suppress_link += 1,
                "br" => self.pending_br = true,
                "img" => self.pending_img_alt = Some(tag.attr("alt").map(str::to_string)),
                other if is_html_block_wrapper_tag(other) => self.html_block_depth += 1,
                _ => {}
            }
        } else {
            match tag.name.as_str() {
                "b" | "strong" => self.suppress_bold = self.suppress_bold.saturating_sub(1),
                "i" | "em" => self.suppress_italic = self.suppress_italic.saturating_sub(1),
                "u" => self.suppress_underline = self.suppress_underline.saturating_sub(1),
                "a" => self.suppress_link = self.suppress_link.saturating_sub(1),
                other if is_html_block_wrapper_tag(other) => {
                    self.html_block_depth = self.html_block_depth.saturating_sub(1);
                }
                _ => {}
            }
        }
    }
}

/// If an opening `<a href="...">` ending at `(run_idx, after_open_byte)` has ZERO visible content
/// before a matching `</a>` in the same or later hidden run, return `(close_run_idx, close_byte_end)`.
fn find_empty_anchor_close(
    runs: &[FlowRun],
    start_run_idx: usize,
    after_open_byte: usize,
) -> Option<(usize, usize)> {
    // Check remainder of the same hidden run first (happens when `p.normalize()` merges adjacent hidden runs).
    if let FlowRunKind::Text(t) = &runs[start_run_idx].kind {
        let mut pos = after_open_byte;
        while pos < t.len() {
            let rest = &t[pos..];
            if let Some(tag) = parse_html_tag(rest) {
                if tag.is_closing && tag.name == "a" {
                    return Some((start_run_idx, pos + tag.len));
                }
                pos += tag.len;
                continue;
            }
            return None;
        }
    }
    // Check subsequent runs: must see only hidden runs until `</a>`.
    for (idx, run) in runs.iter().enumerate().skip(start_run_idx + 1) {
        if run.format.hidden != Some(true) {
            // Any visible run (non-empty text, picture, break, etc.) means the link is NOT empty.
            let is_empty_text = matches!(&run.kind, FlowRunKind::Text(s) if s.is_empty());
            if !is_empty_text {
                return None;
            }
            continue;
        }
        if let FlowRunKind::Text(t) = &run.kind {
            let mut pos = 0usize;
            while pos < t.len() {
                let rest = &t[pos..];
                if let Some(tag) = parse_html_tag(rest) {
                    if tag.is_closing && tag.name == "a" {
                        return Some((idx, pos + tag.len));
                    }
                    pos += tag.len;
                    continue;
                }
                break;
            }
        }
    }
    None
}

/// Coalesce adjacent `hidden == Some(true)` runs (joining `Text` and `LineBreak`/`ClearBreak` as `"\n"`)
/// into single temporary hidden `Text` runs for Markdown serialization. This preserves multi-line tags
/// such as `<a\nhref="...">` as a single parseable tag for `HtmlSerializeState` and `strip_empty_anchor_in_runs`.
fn coalesce_hidden_runs(runs: &[FlowRun]) -> Vec<FlowRun> {
    // limit-ok: bounded by the in-memory paragraph run slice `runs`
    let mut out: Vec<FlowRun> = Vec::with_capacity(runs.len());
    let mut i = 0usize;
    while i < runs.len() {
        if runs[i].format.hidden != Some(true) {
            out.push(runs[i].clone());
            i += 1;
            continue;
        }
        let mut combined = String::new();
        let template = runs[i].clone();
        while i < runs.len() && runs[i].format.hidden == Some(true) {
            match &runs[i].kind {
                FlowRunKind::Text(t) => combined.push_str(t),
                FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => combined.push('\n'),
                _ => {}
            }
            i += 1;
        }
        if !combined.is_empty() {
            let mut merged = template;
            merged.kind = FlowRunKind::Text(combined);
            out.push(merged);
        }
    }
    out
}

/// Whether the first non-hidden non-empty run after `start_run_idx` carries a hyperlink.
fn next_visible_run_has_link(runs: &[FlowRun], start_run_idx: usize) -> bool {
    for run in runs.iter().skip(start_run_idx + 1) {
        if run.format.hidden == Some(true) {
            continue;
        }
        if matches!(&run.kind, FlowRunKind::Text(s) if s.is_empty()) {
            continue;
        }
        return run.link.is_some();
    }
    false
}

/// Strip empty `<a href="..."></a>` pairs (and orphaned `<a href="...">` left after deleting both
/// link text and `</a>`) across a paragraph's serialized token stream (K0188 U9 / T34).
pub(super) fn strip_empty_anchor_in_runs(runs: &[FlowRun]) -> Vec<FlowRun> {
    let mut out = coalesce_hidden_runs(runs);
    // Fast path: only scan if there is at least one hidden text run containing `<a`.
    let has_hidden_a = out.iter().any(|r| {
        r.format.hidden == Some(true)
            && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("<a") || t.contains("<A"))
    });
    if !has_hidden_a {
        return out;
    }
    let mut r_idx = 0usize;
    while r_idx < out.len() {
        if out[r_idx].format.hidden != Some(true) {
            r_idx += 1;
            continue;
        }
        let FlowRunKind::Text(ref text) = out[r_idx].kind else {
            r_idx += 1;
            continue;
        };
        let text_clone = text.clone();
        let mut pos = 0usize;
        let mut modified = false;
        while pos < text_clone.len() {
            let rest = &text_clone[pos..];
            let hlen = super::hidden::span_len(rest);
            if hlen > 0 {
                pos += hlen;
                continue;
            }
            if let Some(tag) = parse_html_tag(rest) {
                if !tag.is_closing
                    && tag.name == "a"
                    && let Some(href) = tag.attr("href")
                {
                    if let Some((close_r_idx, close_end)) = find_empty_anchor_close(&out, r_idx, pos + tag.len) {
                        if close_r_idx == r_idx {
                            // Both open and close in same run: remove `[pos..close_end]`.
                            // limit-ok: bounded by the in-memory hidden run `text_clone`
                            let mut new_s = String::with_capacity(text_clone.len());
                            new_s.push_str(&text_clone[..pos]);
                            new_s.push_str(&text_clone[close_end..]);
                            out[r_idx].kind = FlowRunKind::Text(new_s);
                            modified = true;
                            break;
                        } else {
                            // Open in `r_idx`, close in `close_r_idx`: remove open tag from `r_idx` and close tag from `close_r_idx`.
                            // limit-ok: bounded by the in-memory hidden run `text_clone`
                            let mut new_open = String::with_capacity(text_clone.len());
                            new_open.push_str(&text_clone[..pos]);
                            new_open.push_str(&text_clone[pos + tag.len..]);
                            out[r_idx].kind = FlowRunKind::Text(new_open);
                            if let FlowRunKind::Text(ref close_t) = out[close_r_idx].kind {
                                let close_start = close_end.saturating_sub(4);
                                // limit-ok: bounded by the in-memory hidden run `close_t`
                                let mut new_close = String::with_capacity(close_t.len());
                                new_close.push_str(&close_t[..close_start]);
                                new_close.push_str(&close_t[close_end..]);
                                out[close_r_idx].kind = FlowRunKind::Text(new_close);
                            }
                            modified = true;
                            break;
                        }
                    } else if parse_safe_href(href).is_some() && !next_visible_run_has_link(&out, r_idx) {
                        // Editor deletion removed the link text and `</a>` together, leaving an orphaned `<a href="...">`.
                        // limit-ok: bounded by the in-memory hidden run `text_clone`
                        let mut new_open = String::with_capacity(text_clone.len());
                        new_open.push_str(&text_clone[..pos]);
                        new_open.push_str(&text_clone[pos + tag.len..]);
                        out[r_idx].kind = FlowRunKind::Text(new_open);
                        modified = true;
                        break;
                    }
                }
                pos += tag.len;
                continue;
            }
            pos += rest.chars().next().unwrap().len_utf8();
        }
        if !modified {
            r_idx += 1;
        }
    }
    out.retain(|r| !(r.format.hidden == Some(true) && matches!(&r.kind, FlowRunKind::Text(t) if t.is_empty())));
    out
}

// ============================================================================
// Block-level HTML `<table>` parser with `colspan` / `rowspan` + roundtrip origin
// ============================================================================

struct RawHtmlCell {
    is_th: bool,
    colspan: usize,
    rowspan: usize,
    inner_start: usize,
    inner_end: usize,
}

/// Parse a `<table>...</table>` block starting at `lines[start]`.
/// Returns `Some((next_line_idx, Block::Table(...)))` or `None` if this block should fall back
/// (e.g. contains `<pre>`/`<script>`/`<textarea>`, or has no valid rows/cells).
pub(super) fn parse_html_table_block(
    lines: &[&str],
    start: usize,
    ctx: &mut ParseContext<'_>,
) -> Option<(usize, Block)> {
    // Collect lines until the matching top-level `</table>` (or EOF / hard row cap).
    let mut end_line = start;
    let mut table_depth = 0usize;
    let mut raw = String::new();
    let mut seen_open = false;

    while end_line < lines.len() && end_line - start < MAX_HTML_TABLE_ROWS * 6 {
        let line = lines[end_line];
        if !raw.is_empty() {
            raw.push('\n');
        }
        raw.push_str(line);

        // Scan `<table` and `</table>` tags on this line.
        let mut pos = 0usize;
        while pos < line.len() {
            let rest = &line[pos..];
            if rest.starts_with('<') {
                let hlen = super::hidden::span_len(rest);
                if hlen > 0 {
                    pos += hlen;
                    continue;
                }
                if let Some(tag) = parse_html_tag(rest) {
                    if tag.name == "table" {
                        if !tag.is_closing && !tag.is_self_closing {
                            seen_open = true;
                            table_depth = table_depth.saturating_add(1);
                        } else if tag.is_closing {
                            table_depth = table_depth.saturating_sub(1);
                        }
                    }
                    pos += tag.len;
                    continue;
                }
            }
            pos += rest.chars().next().unwrap().len_utf8();
        }
        end_line += 1;
        if seen_open && table_depth == 0 {
            break;
        }
    }

    if !seen_open {
        return None;
    }
    // Decline `<pre>` / `<script>` / `<textarea>` inside `<table>` so CommonMark Example 148 stays verbatim `MarkdownSource`.
    let raw_lower = raw.to_ascii_lowercase();
    if raw_lower.contains("<pre") || raw_lower.contains("<script") || raw_lower.contains("<textarea") {
        return None;
    }

    // Parse caption and rows from `raw`.
    let mut caption_span: Option<(usize, usize)> = None;
    let mut raw_rows: Vec<Vec<RawHtmlCell>> = Vec::new();
    let mut cur_row: Option<Vec<RawHtmlCell>> = None;
    let mut cur_cell: Option<(bool, usize, usize, usize)> = None; // (is_th, colspan, rowspan, inner_start)
    let mut nested_table_depth = 0usize;

    let mut pos = 0usize;
    let mut top_table_entered = false;
    while pos < raw.len() {
        let rest = &raw[pos..];
        if rest.starts_with('<') {
            let hlen = super::hidden::span_len(rest);
            if hlen > 0 {
                pos += hlen;
                continue;
            }
            if let Some(tag) = parse_html_tag(rest) {
                let tag_start = pos;
                let tag_end = pos + tag.len;
                match tag.name.as_str() {
                    "table" => {
                        if !tag.is_closing && !tag.is_self_closing {
                            if !top_table_entered {
                                top_table_entered = true;
                            } else {
                                nested_table_depth = (nested_table_depth + 1).min(MAX_HTML_TABLE_DEPTH);
                            }
                        } else if tag.is_closing {
                            if nested_table_depth > 0 {
                                nested_table_depth -= 1;
                            } else {
                                // Closing top-level `</table>`: flush open cell and row.
                                if let Some((is_th, cs, rs, istart)) = cur_cell.take() {
                                    cur_row.get_or_insert_with(Vec::new).push(RawHtmlCell {
                                        is_th,
                                        colspan: cs,
                                        rowspan: rs,
                                        inner_start: istart,
                                        inner_end: tag_start,
                                    });
                                }
                                if let Some(r) = cur_row.take()
                                    && !r.is_empty()
                                    && raw_rows.len() < MAX_HTML_TABLE_ROWS
                                {
                                    raw_rows.push(r);
                                }
                                break;
                            }
                        }
                    }
                    "caption" if nested_table_depth == 0 => {
                        if !tag.is_closing && !tag.is_self_closing {
                            // Find closing `</caption>`
                            let after = &raw[tag_end..];
                            if let Some(rel) = find_close_tag_pos(after, "caption") {
                                caption_span = Some((tag_end, tag_end + rel.0));
                                pos = tag_end + rel.1;
                                continue;
                            }
                        }
                    }
                    "colgroup" if nested_table_depth == 0 => {
                        if !tag.is_closing && !tag.is_self_closing {
                            let after = &raw[tag_end..];
                            if let Some((_, close_end)) = find_close_tag_pos(after, "colgroup") {
                                pos = tag_end + close_end;
                                continue;
                            }
                        }
                    }
                    "tr" if nested_table_depth == 0 => {
                        if let Some((is_th, cs, rs, istart)) = cur_cell.take() {
                            cur_row.get_or_insert_with(Vec::new).push(RawHtmlCell {
                                is_th,
                                colspan: cs,
                                rowspan: rs,
                                inner_start: istart,
                                inner_end: tag_start,
                            });
                        }
                        if let Some(r) = cur_row.take()
                            && !r.is_empty()
                            && raw_rows.len() < MAX_HTML_TABLE_ROWS
                        {
                            raw_rows.push(r);
                        }
                        if !tag.is_closing && !tag.is_self_closing {
                            cur_row = Some(Vec::new());
                        }
                    }
                    "th" | "td" if nested_table_depth == 0 => {
                        if !tag.is_closing {
                            // Flush any unclosed previous cell in the same row.
                            if let Some((is_th, cs, rs, istart)) = cur_cell.take() {
                                cur_row.get_or_insert_with(Vec::new).push(RawHtmlCell {
                                    is_th,
                                    colspan: cs,
                                    rowspan: rs,
                                    inner_start: istart,
                                    inner_end: tag_start,
                                });
                            }
                            let is_th = tag.name == "th";
                            let colspan = parse_span_attr(tag.attr("colspan"));
                            let rowspan = parse_span_attr(tag.attr("rowspan"));
                            if tag.is_self_closing {
                                cur_row.get_or_insert_with(Vec::new).push(RawHtmlCell {
                                    is_th,
                                    colspan,
                                    rowspan,
                                    inner_start: tag_end,
                                    inner_end: tag_end,
                                });
                            } else {
                                cur_cell = Some((is_th, colspan, rowspan, tag_end));
                            }
                        } else if let Some((is_th, cs, rs, istart)) = cur_cell.take() {
                            cur_row.get_or_insert_with(Vec::new).push(RawHtmlCell {
                                is_th,
                                colspan: cs,
                                rowspan: rs,
                                inner_start: istart,
                                inner_end: tag_start,
                            });
                        }
                    }
                    _ => {}
                }
                pos = tag_end;
                continue;
            }
        }
        pos += rest.chars().next().unwrap().len_utf8();
    }
    // Flush any unclosed trailing cell / row (T22 malformed unclosed `<table><tr><td>...`).
    if let Some((is_th, cs, rs, istart)) = cur_cell.take() {
        cur_row.get_or_insert_with(Vec::new).push(RawHtmlCell {
            is_th,
            colspan: cs,
            rowspan: rs,
            inner_start: istart,
            inner_end: raw.len(),
        });
    }
    if let Some(r) = cur_row.take()
        && !r.is_empty()
        && raw_rows.len() < MAX_HTML_TABLE_ROWS
    {
        raw_rows.push(r);
    }

    if raw_rows.is_empty() && caption_span.is_none() {
        return None;
    }

    let line_border = FlowBorder {
        width: 635 * 4,
        color: Rgb(0xD0D7DE),
        style: BorderStyle::Single,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    };

    // Grid placement with `colspan` and `rowspan` (K0188 R5-8 / T19 / T20).
    let total_data_rows = raw_rows.len();
    // Active vertical merges keyed by starting grid column: `(remaining_rows, span, is_th)`.
    let mut active_vmerges: HashMap<usize, (usize, usize, bool)> = HashMap::new();
    let mut placed_rows: Vec<(bool, Vec<FlowCell>)> = Vec::with_capacity(total_data_rows + usize::from(caption_span.is_some()));
    let mut cell_origins: Vec<HtmlTableCellOrigin> = Vec::new();
    let mut max_cols = 0usize;
    let row_offset = usize::from(caption_span.is_some());

    let make_empty_cell = |ctx: &mut ParseContext<'_>, span: usize, merge: VerticalMerge, shading: Option<Rgb>| -> FlowCell {
        let mut p = FlowParagraph {
            id: ctx.fresh_id(),
            style: Some(ctx.ensure_table_cell_style()),
            table_style: Some(HTML_TABLE_STYLE_ID.to_string()),
            ..FlowParagraph::default()
        };
        p.resolve(&ctx.styles);
        FlowCell {
            id: ctx.fresh_id(),
            blocks: vec![Block::Paragraph(p)],
            span: span as u32,
            merge,
            shading,
            borders: [Some(line_border), Some(line_border), Some(line_border), Some(line_border)],
            own_borders: [None; 4],
            diagonals: [None; 2],
            anchor: ibis_doc_model::CellAnchor::Top,
            direction: ibis_doc_model::CellDirection::LrTb,
            margins: [0, 108 * 635, 0, 108 * 635],
            no_wrap: false,
            ..FlowCell::default()
        }
    };

    for (r_idx, raw_cells) in raw_rows.into_iter().enumerate() {
        let mut cells: Vec<FlowCell> = Vec::new();
        let mut next_vmerges: HashMap<usize, (usize, usize, bool)> = HashMap::new();
        let mut col = 0usize;
        let all_th = !raw_cells.is_empty() && raw_cells.iter().all(|c| c.is_th);

        // Helper to emit any active vertical-merge continuation cells starting at `col`.
        let emit_continuations = |col: &mut usize,
                                  cells: &mut Vec<FlowCell>,
                                  active: &mut HashMap<usize, (usize, usize, bool)>,
                                  next: &mut HashMap<usize, (usize, usize, bool)>,
                                  ctx: &mut ParseContext<'_>| {
            while let Some((rem, span, is_th)) = active.remove(col) {
                let eff_span = span.min(MAX_HTML_TABLE_COLS.saturating_sub(*col)).max(1);
                cells.push(make_empty_cell(
                    ctx,
                    eff_span,
                    VerticalMerge::Continue,
                    is_th.then_some(Rgb(0xF2F4F8)),
                ));
                if rem > 1 {
                    next.insert(*col, (rem - 1, eff_span, is_th));
                }
                *col += eff_span;
            }
        };

        for rc in raw_cells {
            emit_continuations(&mut col, &mut cells, &mut active_vmerges, &mut next_vmerges, ctx);
            if col >= MAX_HTML_TABLE_COLS {
                break;
            }
            // Clamp colspan so it neither exceeds MAX_HTML_TABLE_COLS nor overlaps an active rowspan column ahead.
            let mut eff_colspan = rc.colspan.min(MAX_HTML_TABLE_COLS - col).max(1);
            for c_check in col..col + eff_colspan {
                if active_vmerges.contains_key(&c_check) {
                    eff_colspan = (c_check - col).max(1);
                    break;
                }
            }
            let remaining_rows = total_data_rows - r_idx;
            let eff_rowspan = rc.rowspan.min(remaining_rows).max(1);
            let merge = if eff_rowspan > 1 {
                next_vmerges.insert(col, (eff_rowspan - 1, eff_colspan, rc.is_th));
                VerticalMerge::Start
            } else {
                VerticalMerge::None
            };

            let raw_inner = &raw[rc.inner_start..rc.inner_end];
            // Strip nested `<table>...</table>` tags safely so malformed deep tables never panic/leak raw tags (T22).
            let cell_text = strip_nested_table_tags(raw_inner);
            let trimmed_cell = cell_text.trim();
            let base_fmt = if rc.is_th {
                RunFormat { bold: Some(true), ..RunFormat::default() }
            } else {
                RunFormat::default()
            };
            let runs = parse_inlines(trimmed_cell, ctx, &base_fmt);
            let mut p = FlowParagraph {
                id: ctx.fresh_id(),
                style: Some(ctx.ensure_table_cell_style()),
                table_style: Some(HTML_TABLE_STYLE_ID.to_string()),
                runs,
                ..FlowParagraph::default()
            };
            p.resolve(&ctx.styles);
            p.normalize();

            // Record initial serialized markdown of this cell so surgical edits know whether this cell changed.
            let empty_comments = HashMap::new();
            let initial_md = serialize_runs_with_sink(&p.runs, ctx.media, &empty_comments, None);
            cell_origins.push(HtmlTableCellOrigin {
                row: r_idx + row_offset,
                cell: cells.len(),
                inner_start: rc.inner_start,
                inner_end: rc.inner_end,
                initial_markdown: initial_md,
            });

            cells.push(FlowCell {
                id: ctx.fresh_id(),
                blocks: vec![Block::Paragraph(p)],
                span: eff_colspan as u32,
                merge,
                shading: rc.is_th.then_some(Rgb(0xF2F4F8)),
                borders: [Some(line_border), Some(line_border), Some(line_border), Some(line_border)],
                own_borders: [None; 4],
                diagonals: [None; 2],
                anchor: ibis_doc_model::CellAnchor::Top,
                direction: ibis_doc_model::CellDirection::LrTb,
                margins: [0, 108 * 635, 0, 108 * 635],
                no_wrap: false,
                ..FlowCell::default()
            });
            col += eff_colspan;
        }

        // Flush any remaining active vertical merges to the right of the row's last HTML cell.
        let mut remaining_cols: Vec<usize> = active_vmerges.keys().copied().collect();
        remaining_cols.sort_unstable();
        for merge_col in remaining_cols {
            while col < merge_col && col < MAX_HTML_TABLE_COLS {
                cells.push(make_empty_cell(ctx, 1, VerticalMerge::None, None));
                col += 1;
            }
            emit_continuations(&mut col, &mut cells, &mut active_vmerges, &mut next_vmerges, ctx);
        }

        max_cols = max_cols.max(col);
        active_vmerges = next_vmerges;
        placed_rows.push((all_th, cells));
    }

    let total_cols = max_cols.clamp(1, MAX_HTML_TABLE_COLS);
    let mut rows: Vec<FlowRow> = Vec::with_capacity(placed_rows.len() + row_offset);

    // Optional `<caption>` as a borderless top merged row (T18).
    if let Some((cap_start, cap_end)) = caption_span {
        let cap_inner = raw[cap_start..cap_end].trim();
        let cap_fmt = RunFormat { bold: Some(true), ..RunFormat::default() };
        let cap_runs = parse_inlines(cap_inner, ctx, &cap_fmt);
        let mut cap_p = FlowParagraph {
            id: ctx.fresh_id(),
            style: Some(ctx.ensure_table_cell_style()),
            table_style: Some(HTML_TABLE_STYLE_ID.to_string()),
            direct: ParaFormat { align: Some(FlowAlign::Center), ..ParaFormat::default() },
            runs: cap_runs,
            ..FlowParagraph::default()
        };
        cap_p.resolve(&ctx.styles);
        cap_p.normalize();
        let empty_comments = HashMap::new();
        let cap_initial = serialize_runs_with_sink(&cap_p.runs, ctx.media, &empty_comments, None);
        cell_origins.push(HtmlTableCellOrigin {
            row: 0,
            cell: 0,
            inner_start: cap_start,
            inner_end: cap_end,
            initial_markdown: cap_initial,
        });
        let cap_cell = FlowCell {
            id: ctx.fresh_id(),
            blocks: vec![Block::Paragraph(cap_p)],
            span: total_cols as u32,
            merge: VerticalMerge::None,
            shading: None,
            borders: [None, None, Some(line_border), None],
            own_borders: [None; 4],
            diagonals: [None; 2],
            anchor: ibis_doc_model::CellAnchor::Top,
            direction: ibis_doc_model::CellDirection::LrTb,
            margins: [0, 108 * 635, 0, 108 * 635],
            no_wrap: false,
            ..FlowCell::default()
        };
        rows.push(FlowRow {
            id: ctx.fresh_id(),
            header: false,
            cells: vec![cap_cell],
            ..FlowRow::default()
        });
    }

    // Pad uneven rows so every row spans `total_cols` cleanly (T21).
    let mut header_prefix = true;
    for (all_th, mut cells) in placed_rows {
        let cur_span: usize = cells.iter().map(|c| c.span.max(1) as usize).sum();
        for _ in cur_span..total_cols {
            cells.push(make_empty_cell(ctx, 1, VerticalMerge::None, None));
        }
        let is_header = header_prefix && all_th;
        if !all_th {
            header_prefix = false;
        }
        rows.push(FlowRow {
            id: ctx.fresh_id(),
            header: is_header,
            cells,
            ..FlowRow::default()
        });
    }

    // Ensure `HTML_TABLE_STYLE_ID` exists in `ctx.styles` so it survives `.docx` roundtrip.
    ctx.ensure_html_table_style();

    let total_width: Emu = 9_360 * 635; // standard A4 body width (~468 pt), matches GFM tables
    let col_w = (total_width / total_cols as i64).max(400 * 635);
    let columns = vec![col_w; total_cols];

    let mut table = FlowTable {
        id: ctx.fresh_id(),
        columns,
        rows,
        indent: 0,
        align: FlowAlign::Left,
        cell_spacing: None,
        borders: [Some(Some(line_border)); 6],
        style: Some(TableStyleRef {
            id: HTML_TABLE_STYLE_ID.to_string(),
            row_band: 1,
            col_band: 1,
        }),
        look: TableLook {
            first_row: true,
            last_row: false,
            first_column: false,
            last_column: false,
            no_hband: false,
            no_vband: true,
        },
        autofit: None,
        floating: None,
        html_origin: Some(Arc::new(HtmlTableOrigin {
            raw,
            cells: cell_origins,
        })),
        ..FlowTable::default()
    };
    table.apply_style(&ctx.styles);
    Some((end_line, Block::Table(table)))
}

fn parse_span_attr(val: Option<&str>) -> usize {
    let Some(s) = val else { return 1 };
    match s.trim().parse::<i64>() {
        Ok(n) if n >= 1 => (n as usize).min(MAX_HTML_CELL_SPAN),
        _ => 1,
    }
}

fn find_close_tag_pos(s: &str, name: &str) -> Option<(usize, usize)> {
    let mut pos = 0usize;
    while pos < s.len() {
        let rest = &s[pos..];
        if rest.starts_with('<')
            && let Some(tag) = parse_html_tag(rest)
        {
            if tag.is_closing && tag.name == name {
                return Some((pos, pos + tag.len));
            }
            pos += tag.len;
            continue;
        }
        pos += rest.chars().next().unwrap().len_utf8();
    }
    None
}

/// Remove nested `<table>`/`<tr>`/`<td>`/`<th>`/`<thead>`/`<tbody>`/`<tfoot>` structural tags inside a cell
/// so malicious deeply nested HTML tables never panic or leak raw tags (T22).
fn strip_nested_table_tags(s: &str) -> String {
    if !s.contains('<') {
        return s.to_string();
    }
    // limit-ok: bounded by the in-memory input slice `s`
    let mut out = String::with_capacity(s.len());
    let mut pos = 0usize;
    while pos < s.len() {
        let rest = &s[pos..];
        if rest.starts_with('<')
            && let Some(tag) = parse_html_tag(rest)
            && matches!(
                tag.name.as_str(),
                "table" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" | "colgroup" | "col" | "caption"
            )
        {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            pos += tag.len;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

/// Serialize a `FlowTable` as HTML `<table>` when it originated from HTML (`t.html_origin.is_some()` or
/// `t.style == HTML_TABLE_STYLE_ID`). Returns `true` if handled, `false` to fall through to GFM pipe table.
pub(super) fn serialize_html_table(
    t: &FlowTable,
    media: &[Media],
    comments: &HashMap<u32, &Comment>,
    out: &mut String,
    mut sink: Option<&mut super::migrate::StructuredExportSink>,
) -> bool {
    let is_html_style = t
        .style
        .as_ref()
        .is_some_and(|s| s.id == HTML_TABLE_STYLE_ID);
    if t.html_origin.is_none() && !is_html_style {
        return false;
    }

    let cell_to_text = |cell: &FlowCell, sink: &mut Option<&mut super::migrate::StructuredExportSink>| -> String {
        let mut parts = Vec::new();
        for b in &cell.blocks {
            if let Block::Paragraph(p) = b {
                parts.push(serialize_runs_with_sink(&p.runs, media, comments, sink.as_deref_mut()));
            }
        }
        parts.join("<br>")
    };

    if let Some(origin) = &t.html_origin {
        // Verify grid structure still matches the recorded cell origins.
        let structure_ok = origin
            .cells
            .iter()
            .all(|co| t.rows.get(co.row).and_then(|r| r.cells.get(co.cell)).is_some());
        if structure_ok {
            let mut edits: Vec<(usize, usize, String)> = Vec::new();
            for co in &origin.cells {
                let cell = &t.rows[co.row].cells[co.cell];
                let current = cell_to_text(cell, &mut sink);
                if current != co.initial_markdown {
                    edits.push((co.inner_start, co.inner_end, current));
                }
            }
            if edits.is_empty() {
                out.push_str(&origin.raw);
                out.push_str("\n\n");
                return true;
            }
            // Apply cell-text edits in reverse byte-offset order so earlier spans remain valid!
            edits.sort_by(|a, b| b.0.cmp(&a.0));
            let mut spliced = origin.raw.clone();
            let mut ok = true;
            let mut prev_start = spliced.len();
            for (start, end, replacement) in edits {
                if start <= end && end <= prev_start && spliced.is_char_boundary(start) && spliced.is_char_boundary(end) {
                    spliced.replace_range(start..end, &replacement);
                    prev_start = start;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push_str(&spliced);
                out.push_str("\n\n");
                return true;
            }
        }
    }

    // Fallback (after `.docx` reload or structural row/col edit): emit clean HTML `<table>`.
    out.push_str("<table>\n");
    for (r_idx, row) in t.rows.iter().enumerate() {
        out.push_str("<tr>");
        let mut col = 0usize;
        for cell in &row.cells {
            let span = cell.span.max(1) as usize;
            if cell.merge == VerticalMerge::Continue {
                col += span;
                continue;
            }
            let is_th = row.header || cell.shading == Some(Rgb(0xF2F4F8));
            let tag = if is_th { "th" } else { "td" };
            let mut rowspan = 1usize;
            if cell.merge == VerticalMerge::Start {
                for next_row in &t.rows[r_idx + 1..] {
                    let mut nc = 0usize;
                    let mut continued = false;
                    for ncell in &next_row.cells {
                        if nc == col && ncell.merge == VerticalMerge::Continue {
                            continued = true;
                            break;
                        }
                        nc += ncell.span.max(1) as usize;
                    }
                    if continued {
                        rowspan += 1;
                    } else {
                        break;
                    }
                }
            }
            out.push('<');
            out.push_str(tag);
            if span > 1 {
                out.push_str(&format!(" colspan=\"{span}\""));
            }
            if rowspan > 1 {
                out.push_str(&format!(" rowspan=\"{rowspan}\""));
            }
            out.push('>');
            out.push_str(&cell_to_text(cell, &mut sink));
            out.push_str("</");
            out.push_str(tag);
            out.push('>');
            col += span;
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n\n");
    true
}
