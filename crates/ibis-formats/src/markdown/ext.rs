// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #421: preprocessing for common extended Markdown conventions:
//! 1. OSS documentation alert containers (`:::info`, `:::tip`, `:::warning`, `:::danger`,
//!    `:::caution`, `:::note`, `:::message`, `:::message alert`) with optional custom titles,
//!    strict leading-token matching, and code-fence exclusion.
//! 2. Academic BibTeX citations (inline `` ```bibtex `` or frontmatter `bibliography:` under
//!    `base_dir`) resolving `[@key]` / `[@a; @b]` and generating a References section only when
//!    at least one bibliography entry is present.
//! 3. Quarto / Pandoc cross-references (`{#fig:id}`, `{#tbl:id}`, `{#eq:id}`, `{#sec:id}` <->
//!    `@fig:id` etc.) with per-category numbering and guards against code spans, code blocks,
//!    undefined IDs, and email addresses.
//!
//! Fast guard: ordinary CommonMark documents containing none of these tokens bypass preprocessing
//! completely with zero allocation (`Cow::Borrowed`).

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

/// Maximum size of a local `.bib` file loaded via YAML frontmatter `bibliography:` (2 MiB).
#[cfg(not(target_family = "wasm"))]
const MAX_BIB_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum number of BibTeX entries accepted per document.
const MAX_BIB_ENTRIES: usize = 10_000;

/// Preprocess extended Markdown conventions when present, returning `Cow::Borrowed(body)` untouched
/// when none of the extension tokens appear.
pub(super) fn preprocess_markdown<'a>(
    body: &'a str,
    frontmatter: Option<&str>,
    base_dir: Option<&Path>,
) -> Cow<'a, str> {
    let fm_bibs = frontmatter.map(extract_frontmatter_bibliographies).unwrap_or_default();
    let has_container = body.contains(":::");
    let has_bibtex = !fm_bibs.is_empty() || find_ascii_ci(body, "bibtex").is_some();
    let has_xref = body.contains("{#fig:")
        || body.contains("{#tbl:")
        || body.contains("{#eq:")
        || body.contains("{#sec:");

    if !has_container && !has_bibtex && !has_xref {
        return Cow::Borrowed(body);
    }

    let mut current = Cow::Borrowed(body);
    if has_container {
        if let Some(next) = transform_oss_containers(&current) {
            current = Cow::Owned(next);
        }
    }
    if has_bibtex {
        if let Some(next) = transform_bibtex(&current, &fm_bibs, base_dir) {
            current = Cow::Owned(next);
        }
    }
    if has_xref {
        if let Some(next) = transform_quarto_xrefs(&current) {
            current = Cow::Owned(next);
        }
    }
    current
}

/// Case-insensitive ASCII substring search shared between `markdown.rs` and `ext.rs`.
pub(super) fn find_ascii_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    let nb = needle_lower.as_bytes();
    if nb.is_empty() || haystack.len() < nb.len() {
        return None;
    }
    haystack
        .as_bytes()
        .windows(nb.len())
        .position(|w| w.eq_ignore_ascii_case(nb))
}

fn has_japanese_chars(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{3040}'..='\u{30FF}').contains(&c)
            || ('\u{4E00}'..='\u{9FFF}').contains(&c)
            || ('\u{3400}'..='\u{4DBF}').contains(&c)
    })
}

/// Detect a Markdown fenced code block opening (` ``` ` or `~~~` with 0..=3 leading spaces).
/// Returns `(fence_char, fence_len, info_string)` if the line opens a fence.
fn parse_fence_open(line: &str) -> Option<(u8, usize, &str)> {
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return None;
    }
    let rest = &line[spaces..];
    let first = *rest.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let len = rest.bytes().take_while(|&b| b == first).count();
    if len < 3 {
        return None;
    }
    let info = &rest[len..];
    // Per CommonMark, backtick fence info strings cannot contain backticks.
    if first == b'`' && info.contains('`') {
        return None;
    }
    Some((first, len, info))
}

fn is_fence_close(line: &str, ch: u8, min_len: usize) -> bool {
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return false;
    }
    let rest = &line[spaces..];
    let len = rest.bytes().take_while(|&b| b == ch).count();
    len >= min_len && rest[len..].trim().is_empty()
}

// ============================================================================
// 1. OSS Alert Containers (Docusaurus / VitePress / Zenn)
// ============================================================================

/// Match one of the 8 OSS container directives by strict leading token:
/// `:::info`, `:::tip`, `:::warning`, `:::danger`, `:::caution`, `:::note`,
/// `:::message`, `:::message alert`.
/// Rejects `:::notes`, `:::details`, MyST `:::{warning}`, `::::info`, `::: pagebreak`, etc.
fn parse_oss_container_open(line: &str) -> Option<(&'static str, Option<String>)> {
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return None;
    }
    let trimmed = line[spaces..].trim_end();
    let after_colons = trimmed.strip_prefix(":::")?;
    // Reject 4+ colons (`::::`) or MyST brace syntax (`:::{warning}`).
    if after_colons.starts_with(':') || after_colons.starts_with('{') {
        return None;
    }
    // Allow optional single/multiple spaces after `:::` (VitePress writes `::: info Title`,
    // Docusaurus/Zenn write `:::info` / `:::message alert`).
    let rest = after_colons.trim_start_matches([' ', '\t']);
    if rest.is_empty() {
        return None;
    }

    // Split the first token strictly at ASCII whitespace (or `[` for Docusaurus `:::info[Title]`).
    let tok_end = rest
        .find(|c: char| c.is_ascii_whitespace() || c == '[')
        .unwrap_or(rest.len());
    let token = &rest[..tok_end];
    let tail = &rest[tok_end..];

    let extract_title = |raw_tail: &str| -> Option<String> {
        let t = raw_tail.trim();
        if t.is_empty() {
            return None;
        }
        let clean = t
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(t)
            .trim();
        (!clean.is_empty()).then(|| clean.to_string())
    };

    // Strict token match (ASCII case-insensitive).
    if token.eq_ignore_ascii_case("message") {
        let after_msg = tail.trim_start_matches([' ', '\t']);
        if let Some(after_alert) = strip_token_ci(after_msg, "alert") {
            return Some(("WARNING", extract_title(after_alert)));
        }
        return Some(("NOTE", extract_title(tail)));
    }
    let alert_kind = if token.eq_ignore_ascii_case("info") || token.eq_ignore_ascii_case("note") {
        "NOTE"
    } else if token.eq_ignore_ascii_case("tip") {
        "TIP"
    } else if token.eq_ignore_ascii_case("warning") {
        "WARNING"
    } else if token.eq_ignore_ascii_case("danger") || token.eq_ignore_ascii_case("caution") {
        "CAUTION"
    } else {
        return None;
    };
    Some((alert_kind, extract_title(tail)))
}

fn strip_token_ci<'a>(s: &'a str, expected_lower: &str) -> Option<&'a str> {
    if s.len() < expected_lower.len() {
        return None;
    }
    let (head, tail) = s.split_at(expected_lower.len());
    if !head.eq_ignore_ascii_case(expected_lower) {
        return None;
    }
    if tail.is_empty() || tail.starts_with(|c: char| c.is_ascii_whitespace() || c == '[') {
        Some(tail)
    } else {
        None
    }
}

fn is_oss_container_close(line: &str) -> bool {
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    spaces <= 3 && line[spaces..].trim_end() == ":::"
}

fn transform_oss_containers(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut changed = false;
    let mut fence: Option<(u8, usize)> = None;
    let mut i = 0;

    while i < lines.len() {
        let raw = lines[i].strip_suffix('\r').unwrap_or(lines[i]);

        if let Some((ch, len)) = fence {
            out.push(raw.to_string());
            if is_fence_close(raw, ch, len) {
                fence = None;
            }
            i += 1;
            continue;
        }

        if let Some((ch, len, _)) = parse_fence_open(raw) {
            fence = Some((ch, len));
            out.push(raw.to_string());
            i += 1;
            continue;
        }

        if let Some((kind, title)) = parse_oss_container_open(raw) {
            changed = true;
            i += 1;
            let mut inner_lines: Vec<&str> = Vec::new();
            let mut inner_fence: Option<(u8, usize)> = None;
            while i < lines.len() {
                let l = lines[i].strip_suffix('\r').unwrap_or(lines[i]);
                if let Some((fch, flen)) = inner_fence {
                    inner_lines.push(l);
                    if is_fence_close(l, fch, flen) {
                        inner_fence = None;
                    }
                    i += 1;
                    continue;
                }
                if let Some((fch, flen, _)) = parse_fence_open(l) {
                    inner_fence = Some((fch, flen));
                    inner_lines.push(l);
                    i += 1;
                    continue;
                }
                if is_oss_container_close(l) {
                    i += 1;
                    break;
                }
                inner_lines.push(l);
                i += 1;
            }

            if out.last().is_some_and(|prev| !prev.is_empty()) {
                out.push(String::new());
            }
            if let Some(t) = title {
                out.push(format!("> [!{kind}] {t}"));
            } else {
                out.push(format!("> [!{kind}]"));
            }
            for body_line in inner_lines {
                if body_line.trim().is_empty() {
                    out.push(">".to_string());
                } else {
                    out.push(format!("> {body_line}"));
                }
            }
            // Ensure separation from any following paragraph.
            if i < lines.len() {
                let next = lines[i].strip_suffix('\r').unwrap_or(lines[i]);
                if !next.trim().is_empty() {
                    out.push(String::new());
                }
            }
            continue;
        }

        out.push(raw.to_string());
        i += 1;
    }

    changed.then(|| out.join("\n"))
}

// ============================================================================
// 2. BibTeX Parsing, Citations, and References Generation
// ============================================================================

#[derive(Clone, Debug)]
struct BibEntry {
    key: String,
    fields: HashMap<String, String>,
}

fn extract_frontmatter_bibliographies(fm: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut in_bib_list = false;
    for raw in fm.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
        if in_bib_list {
            if indent > 0 {
                if let Some(item) = trimmed.strip_prefix("- ") {
                    let clean = unquote_simple(item.trim());
                    if !clean.is_empty() {
                        paths.push(clean);
                    }
                    continue;
                }
            }
            in_bib_list = false;
        }
        if indent == 0
            && let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("bibliography")
        {
            let v = v.trim();
            if v.is_empty() {
                in_bib_list = true;
            } else if let Some(inner) = v.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                for part in inner.split(',') {
                    let clean = unquote_simple(part.trim());
                    if !clean.is_empty() {
                        paths.push(clean);
                    }
                }
            } else {
                let clean = unquote_simple(v);
                if !clean.is_empty() {
                    paths.push(clean);
                }
            }
        }
    }
    paths
}

fn unquote_simple(s: &str) -> String {
    let s = s.trim();
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// Load a relative local `.bib` file strictly confined within `base_dir` (D2 option B).
/// Rejects absolute paths, `..` traversal, symlinks escaping `base_dir`, non-`.bib` extensions,
/// and files exceeding `MAX_BIB_BYTES`.
#[cfg(not(target_family = "wasm"))]
fn load_local_bibliography(rel_path: &str, base_dir: Option<&Path>) -> Option<String> {
    let base_dir = base_dir?;
    let clean = rel_path.trim();
    if clean.is_empty()
        || clean.contains('\0')
        || clean.starts_with("http://")
        || clean.starts_with("https://")
        || clean.starts_with("file:")
        || clean.starts_with("data:")
    {
        return None;
    }
    let rel = Path::new(clean);
    if rel.is_absolute() {
        return None;
    }
    for comp in rel.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return None;
        }
    }
    if !rel
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
    {
        return None;
    }
    let canon_base = std::fs::canonicalize(base_dir).ok()?;
    let canon_file = std::fs::canonicalize(base_dir.join(rel)).ok()?;
    if !canon_file.starts_with(&canon_base) {
        return None;
    }
    let meta = std::fs::metadata(&canon_file).ok()?;
    if !meta.is_file() || meta.len() > MAX_BIB_BYTES {
        return None;
    }
    std::fs::read_to_string(&canon_file).ok()
}

#[cfg(target_family = "wasm")]
fn load_local_bibliography(_rel_path: &str, _base_dir: Option<&Path>) -> Option<String> {
    None
}

/// Parse BibTeX entries (`@type{key, field = {value}, ...}`) iteratively with bounded nesting.
fn parse_bibtex_entries(src: &str, out: &mut HashMap<String, BibEntry>) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len && out.len() < MAX_BIB_ENTRIES {
        // Find next `@` outside line comments `%...`.
        if bytes[i] == b'%' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        i += 1;
        let type_start = i;
        while i < len && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let entry_type = &src[type_start..i];
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || (bytes[i] != b'{' && bytes[i] != b'(') {
            continue;
        }
        let open_ch = bytes[i];
        let close_ch = if open_ch == b'{' { b'}' } else { b')' };
        i += 1;

        // Skip @comment / @preamble / @string safely.
        let skip_entry = entry_type.eq_ignore_ascii_case("comment")
            || entry_type.eq_ignore_ascii_case("preamble")
            || entry_type.eq_ignore_ascii_case("string")
            || entry_type.is_empty();

        // Find matching closing delimiter for the whole entry.
        let body_start = i;
        let mut depth = 1usize;
        let mut in_quotes = false;
        while i < len && depth > 0 {
            let b = bytes[i];
            if b == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if b == b'"' && depth == 1 {
                in_quotes = !in_quotes;
            } else if !in_quotes {
                if b == open_ch {
                    depth += 1;
                } else if b == close_ch {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            i += 1;
        }
        if depth != 0 {
            // Unclosed malformed entry: stop safely without panicking.
            break;
        }
        let body = &src[body_start..i];
        i += 1; // consume closing delimiter

        if skip_entry {
            continue;
        }
        if let Some(entry) = parse_bibtex_entry_body(body) {
            out.entry(entry.key.clone()).or_insert(entry);
        }
    }
}

fn parse_bibtex_entry_body(body: &str) -> Option<BibEntry> {
    let comma = body.find(',')?;
    let key = body[..comma].trim();
    if key.is_empty() || key.chars().any(char::is_whitespace) {
        return None;
    }
    let mut fields = HashMap::new();
    let rest = &body[comma + 1..];
    let bytes = rest.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let name_start = i;
        while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
        {
            i += 1;
        }
        let name = rest[name_start..i].trim().to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if name.is_empty() || i >= len || bytes[i] != b'=' {
            // Malformed field: skip to next comma.
            while i < len && bytes[i] != b',' {
                i += 1;
            }
            continue;
        }
        i += 1; // consume '='
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let raw_val = if bytes[i] == b'{' {
            i += 1;
            let start = i;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'{' {
                    depth += 1;
                } else if bytes[i] == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                i += 1;
            }
            if depth != 0 {
                break;
            }
            let slice = &rest[start..i];
            i += 1;
            clean_bibtex_value(slice)
        } else if bytes[i] == b'"' {
            i += 1;
            let start = i;
            let mut depth = 0usize;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'{' {
                    depth += 1;
                } else if bytes[i] == b'}' {
                    depth = depth.saturating_sub(1);
                } else if bytes[i] == b'"' && depth == 0 {
                    break;
                }
                i += 1;
            }
            if i >= len {
                break;
            }
            let slice = &rest[start..i];
            i += 1;
            clean_bibtex_value(slice)
        } else {
            let start = i;
            while i < len && bytes[i] != b',' && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
            clean_bibtex_value(&rest[start..i])
        };
        if !raw_val.is_empty() {
            fields.insert(name, raw_val);
        }
    }

    Some(BibEntry {
        key: key.to_string(),
        fields,
    })
}

fn clean_bibtex_value(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for ch in raw.chars() {
        if ch == '{' || ch == '}' {
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim_end().to_string()
}

fn format_bib_reference(entry: &BibEntry) -> String {
    let author = entry
        .fields
        .get("author")
        .map(|a| a.replace(" and ", ", "))
        .unwrap_or_default();
    let year = entry.fields.get("year").map(String::as_str).unwrap_or("");
    let title = entry.fields.get("title").map(String::as_str).unwrap_or(&entry.key);
    let venue = entry
        .fields
        .get("journal")
        .or_else(|| entry.fields.get("booktitle"))
        .or_else(|| entry.fields.get("publisher"))
        .map(String::as_str)
        .unwrap_or("");

    let mut parts = Vec::new();
    if !author.is_empty() {
        if !year.is_empty() {
            parts.push(format!("{author} ({year})."));
        } else {
            parts.push(format!("{author}."));
        }
    } else if !year.is_empty() {
        parts.push(format!("({year})."));
    }
    parts.push(format!("*{title}*."));
    if !venue.is_empty() {
        parts.push(format!("{venue}."));
    }
    if let Some(doi) = entry.fields.get("doi") {
        parts.push(format!("DOI: {doi}."));
    } else if let Some(url) = entry.fields.get("url") {
        parts.push(url.clone());
    }
    parts.join(" ")
}

fn transform_bibtex(text: &str, fm_bibs: &[String], base_dir: Option<&Path>) -> Option<String> {
    let mut entries: HashMap<String, BibEntry> = HashMap::new();
    for bib_path in fm_bibs {
        if let Some(content) = load_local_bibliography(bib_path, base_dir) {
            parse_bibtex_entries(&content, &mut entries);
        }
    }

    // Pass 1: extract inline ```bibtex fences and strip them from body.
    let lines: Vec<&str> = text.split('\n').collect();
    let mut stripped_lines: Vec<String> = Vec::new();
    let mut had_inline_bibtex = false;
    let mut fence: Option<(u8, usize)> = None;
    let mut i = 0;

    while i < lines.len() {
        let raw = lines[i].strip_suffix('\r').unwrap_or(lines[i]);
        if let Some((ch, len)) = fence {
            stripped_lines.push(raw.to_string());
            if is_fence_close(raw, ch, len) {
                fence = None;
            }
            i += 1;
            continue;
        }
        if let Some((ch, len, info)) = parse_fence_open(raw) {
            let lang = info.split_whitespace().next().unwrap_or("");
            if lang.eq_ignore_ascii_case("bibtex") {
                had_inline_bibtex = true;
                let mut block = String::new();
                i += 1;
                while i < lines.len() {
                    let l = lines[i].strip_suffix('\r').unwrap_or(lines[i]);
                    if is_fence_close(l, ch, len) {
                        i += 1;
                        break;
                    }
                    block.push_str(l);
                    block.push('\n');
                    i += 1;
                }
                parse_bibtex_entries(&block, &mut entries);
                continue;
            }
            fence = Some((ch, len));
            stripped_lines.push(raw.to_string());
            i += 1;
            continue;
        }
        stripped_lines.push(raw.to_string());
        i += 1;
    }

    if entries.is_empty() {
        // R4 / R8(d): no valid bibliography entries -> do NOT touch `[@...]`.
        // If there was a malformed ```bibtex block, return the stripped text so raw block doesn't leak.
        return had_inline_bibtex.then(|| stripped_lines.join("\n"));
    }

    // Pass 2: replace `[@key]` and `[@a; @b]` outside code fences and inline code spans.
    let mut cite_order: Vec<String> = Vec::new();
    let mut cite_num: HashMap<String, usize> = HashMap::new();
    let mut out_lines: Vec<String> = Vec::new();
    let mut fence2: Option<(u8, usize)> = None;
    let mut any_replaced = false;

    for line in &stripped_lines {
        if let Some((ch, len)) = fence2 {
            out_lines.push(line.clone());
            if is_fence_close(line, ch, len) {
                fence2 = None;
            }
            continue;
        }
        if let Some((ch, len, _)) = parse_fence_open(line) {
            fence2 = Some((ch, len));
            out_lines.push(line.clone());
            continue;
        }
        let (rewritten, changed) = replace_citations_in_line(line, &entries, &mut cite_num, &mut cite_order);
        if changed {
            any_replaced = true;
        }
        out_lines.push(rewritten);
    }

    if !cite_order.is_empty() {
        let joined_preview = out_lines.join("\n");
        let heading = if has_japanese_chars(&joined_preview) {
            "## 参考文献"
        } else {
            "## References"
        };
        if out_lines.last().is_some_and(|l| !l.trim().is_empty()) {
            out_lines.push(String::new());
        }
        out_lines.push(heading.to_string());
        out_lines.push(String::new());
        for (idx, key) in cite_order.iter().enumerate() {
            if let Some(entry) = entries.get(key) {
                out_lines.push(format!("{}. {}", idx + 1, format_bib_reference(entry)));
            }
        }
        return Some(out_lines.join("\n"));
    }

    (had_inline_bibtex || any_replaced).then(|| out_lines.join("\n"))
}

fn replace_citations_in_line(
    line: &str,
    entries: &HashMap<String, BibEntry>,
    cite_num: &mut HashMap<String, usize>,
    cite_order: &mut Vec<String>,
) -> (String, bool) {
    if !line.contains("[@") {
        return (line.to_string(), false);
    }
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = String::new();
    let mut i = 0;
    let mut changed = false;

    while i < len {
        // Skip inline code spans verbatim.
        if bytes[i] == b'`' {
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(end) = find_closing_backticks(line, i + ticks, ticks) {
                out.push_str(&line[i..end]);
                i = end;
                continue;
            }
        }
        if bytes[i] == b'[' && i + 1 < len && bytes[i + 1] == b'@' {
            if let Some(rel_close) = line[i + 1..].find(']') {
                let inner = &line[i + 1..i + 1 + rel_close];
                // Do not treat Markdown links `[@foo](url)` as citations.
                let after_bracket = i + 1 + rel_close + 1;
                if bytes.get(after_bracket) != Some(&b'(') {
                    if let Some(rendered) = resolve_citation_group(inner, entries, cite_num, cite_order) {
                        out.push_str(&rendered);
                        i = after_bracket;
                        changed = true;
                        continue;
                    }
                }
            }
        }
        let Some(ch) = line[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, changed)
}

fn resolve_citation_group(
    inner: &str,
    entries: &HashMap<String, BibEntry>,
    cite_num: &mut HashMap<String, usize>,
    cite_order: &mut Vec<String>,
) -> Option<String> {
    let mut nums = Vec::new();
    for part in inner.split(';') {
        let p = part.trim();
        let after_at = p.strip_prefix('@')?;
        let key_len = after_at
            .bytes()
            .take_while(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.'))
            .count();
        if key_len == 0 {
            return None;
        }
        let key = &after_at[..key_len];
        if !entries.contains_key(key) {
            return None;
        }
        let n = if let Some(&existing) = cite_num.get(key) {
            existing
        } else {
            let next = cite_order.len() + 1;
            cite_order.push(key.to_string());
            cite_num.insert(key.to_string(), next);
            next
        };
        let suffix = after_at[key_len..].trim();
        if suffix.is_empty() {
            nums.push(n.to_string());
        } else {
            nums.push(format!("{n}{suffix}"));
        }
    }
    (!nums.is_empty()).then(|| format!("[{}]", nums.join(", ")))
}

fn find_closing_backticks(s: &str, start: usize, ticks: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if run == ticks {
                return Some(i + run);
            }
            i += run;
            continue;
        }
        i += 1;
    }
    None
}

// ============================================================================
// 3. Quarto / Pandoc Cross-References (`{#fig:id}`, `@fig:id`, etc.)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum XrefKind {
    Fig,
    Tbl,
    Eq,
    Sec,
}

impl XrefKind {
    fn from_prefix(prefix: &str) -> Option<Self> {
        match prefix {
            "fig" => Some(Self::Fig),
            "tbl" => Some(Self::Tbl),
            "eq" => Some(Self::Eq),
            "sec" => Some(Self::Sec),
            _ => None,
        }
    }

    fn format_label(self, num: usize, jp: bool) -> String {
        if jp {
            match self {
                Self::Fig => format!("図{num}"),
                Self::Tbl => format!("表{num}"),
                Self::Eq => format!("式({num})"),
                Self::Sec => format!("第{num}節"),
            }
        } else {
            match self {
                Self::Fig => format!("Figure {num}"),
                Self::Tbl => format!("Table {num}"),
                Self::Eq => format!("Equation {num}"),
                Self::Sec => format!("Section {num}"),
            }
        }
    }
}

fn is_xref_id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_email_before_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'+' | b'%')
}

/// Find a `{#kind:id ...}` attribute token in `line` (outside inline code spans).
/// Returns `(brace_start, brace_end, kind, full_id, remaining_attrs_inside_braces)`.
fn find_xref_def_in_line(line: &str) -> Option<(usize, usize, XrefKind, String, String)> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'`' {
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(end) = find_closing_backticks(line, i + ticks, ticks) {
                i = end;
                continue;
            }
        }
        if bytes[i] == b'{' && i + 1 < len && bytes[i + 1] == b'#' {
            if let Some(rel_close) = line[i + 1..].find('}') {
                let brace_end = i + 1 + rel_close + 1;
                let inner = &line[i + 1..i + 1 + rel_close];
                let mut matched: Option<(XrefKind, String)> = None;
                let mut kept_tokens = Vec::new();
                for tok in inner.split_whitespace() {
                    if matched.is_none()
                        && let Some(after_hash) = tok.strip_prefix('#')
                        && let Some((pref, id_part)) = after_hash.split_once(':')
                        && let Some(kind) = XrefKind::from_prefix(pref)
                        && !id_part.is_empty()
                        && id_part.bytes().all(is_xref_id_byte)
                    {
                        matched = Some((kind, after_hash.to_string()));
                        continue;
                    }
                    kept_tokens.push(tok);
                }
                if let Some((kind, full_id)) = matched {
                    return Some((i, brace_end, kind, full_id, kept_tokens.join(" ")));
                }
            }
        }
        let Some(ch) = line[i..].chars().next() else {
            break;
        };
        i += ch.len_utf8();
    }
    None
}

fn transform_quarto_xrefs(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let jp = has_japanese_chars(text);

    // Pass 1: collect all cross-reference definitions outside code fences.
    let mut counters: HashMap<XrefKind, usize> = HashMap::new();
    let mut defs: HashMap<String, (XrefKind, usize)> = HashMap::new();
    let mut fence: Option<(u8, usize)> = None;

    for raw_line in &lines {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if let Some((ch, len)) = fence {
            if is_fence_close(line, ch, len) {
                fence = None;
            }
            continue;
        }
        if let Some((ch, len, _)) = parse_fence_open(line) {
            fence = Some((ch, len));
            continue;
        }
        if let Some((_, _, kind, full_id, _)) = find_xref_def_in_line(line) {
            // R8(e): duplicate ID keeps its first assigned number without panicking.
            defs.entry(full_id).or_insert_with(|| {
                let c = counters.entry(kind).or_insert(0);
                *c += 1;
                (kind, *c)
            });
        }
    }

    if defs.is_empty() {
        return None;
    }

    // Pass 2: rewrite definitions and resolve `@kind:id` references outside code fences & code spans.
    let mut out: Vec<String> = Vec::new();
    let mut fence2: Option<(u8, usize)> = None;

    for raw_line in &lines {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if let Some((ch, len)) = fence2 {
            out.push(line.to_string());
            if is_fence_close(line, ch, len) {
                fence2 = None;
            }
            continue;
        }
        if let Some((ch, len, _)) = parse_fence_open(line) {
            fence2 = Some((ch, len));
            out.push(line.to_string());
            continue;
        }

        let rewritten_def = rewrite_xref_definition_line(line, &defs, jp);
        let rewritten_refs = replace_xref_refs_in_line(&rewritten_def, &defs, jp);
        out.push(rewritten_refs);
    }

    Some(out.join("\n"))
}

fn rewrite_xref_definition_line(
    line: &str,
    defs: &HashMap<String, (XrefKind, usize)>,
    jp: bool,
) -> String {
    let Some((b_start, b_end, kind, full_id, kept_attrs)) = find_xref_def_in_line(line) else {
        return line.to_string();
    };
    let Some(&(_, num)) = defs.get(&full_id) else {
        return line.to_string();
    };
    let label = kind.format_label(num, jp);
    let before = line[..b_start].trim_end();
    let after = line[b_end..].trim_start();
    let attr_tail = if kept_attrs.is_empty() {
        String::new()
    } else {
        format!(" {{{kept_attrs}}}")
    };

    match kind {
        XrefKind::Sec => {
            // ATX heading: `## Title {#sec:intro}` -> `## 1. Title {#sec:intro}` (preserves bookmark).
            let trimmed = before.trim_start();
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                let heading_body = trimmed[hashes + 1..].trim();
                let rebuilt = format!("{} {num}. {heading_body} {{#{full_id}}}", &trimmed[..hashes]);
                return if after.is_empty() {
                    rebuilt
                } else {
                    format!("{rebuilt} {after}")
                };
            }
            format!("{label}: {before}{attr_tail}")
        }
        XrefKind::Fig => {
            // Image caption: `![Caption](path){#fig:arch}` -> `![図1: Caption](path)` + visible caption line.
            if let Some(img_start) = before.find("![")
                && let Some(rel_alt_end) = before[img_start + 2..].find("](")
            {
                let alt_start = img_start + 2;
                let alt_end = alt_start + rel_alt_end;
                let alt = before[alt_start..alt_end].trim();
                let captioned_alt = if alt.is_empty() {
                    label.clone()
                } else {
                    format!("{label}: {alt}")
                };
                let mut img_line = String::new();
                img_line.push_str(&before[..alt_start]);
                img_line.push_str(&captioned_alt);
                img_line.push_str(&before[alt_end..]);
                if !kept_attrs.is_empty() {
                    img_line.push_str(&format!("{{{kept_attrs}}}"));
                }
                if !after.is_empty() {
                    img_line.push(' ');
                    img_line.push_str(after);
                }
                return format!("{img_line}\n\n{captioned_alt}");
            }
            let caption = before.strip_prefix(": ").unwrap_or(before).trim();
            if caption.is_empty() {
                format!("{label}{attr_tail}")
            } else {
                format!("{label}: {caption}{attr_tail}")
            }
        }
        XrefKind::Tbl => {
            let caption = before.strip_prefix(": ").unwrap_or(before).trim();
            if caption.is_empty() {
                format!("{label}{attr_tail}")
            } else {
                format!("{label}: {caption}{attr_tail}")
            }
        }
        XrefKind::Eq => {
            // Display math ending with `$$` + `{#eq:loss}`: keep clean `$$` so display math parses,
            // and place the numbered equation label right below it.
            let eq_tag = if jp {
                label.clone()
            } else {
                format!("({num})")
            };
            if before.trim_end().ends_with("$$") {
                format!("{before}\n\n{eq_tag}")
            } else if before.is_empty() {
                eq_tag
            } else {
                format!("{before} {eq_tag}{attr_tail}")
            }
        }
    }
}

fn replace_xref_refs_in_line(
    line: &str,
    defs: &HashMap<String, (XrefKind, usize)>,
    jp: bool,
) -> String {
    if !line.contains('@') {
        return line.to_string();
    }
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = String::new();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'`' {
            let ticks = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(end) = find_closing_backticks(line, i + ticks, ticks) {
                out.push_str(&line[i..end]);
                i = end;
                continue;
            }
        }
        if bytes[i] == b'@' {
            let prev_is_email = i > 0 && is_email_before_byte(bytes[i - 1]);
            if !prev_is_email {
                let after = &line[i + 1..];
                if let Some((pref, rest)) = after.split_once(':')
                    && XrefKind::from_prefix(pref).is_some()
                {
                    let id_len = rest.bytes().take_while(|&b| is_xref_id_byte(b)).count();
                    if id_len > 0 {
                        let full_id = &after[..pref.len() + 1 + id_len];
                        if let Some(&(kind, num)) = defs.get(full_id) {
                            out.push_str(&kind.format_label(num, jp));
                            i += 1 + full_id.len();
                            continue;
                        }
                    }
                }
            }
        }
        let Some(ch) = line[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
