// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Reading a Marp deck's Markdown (GitHub #404): the front matter, the slides it is cut into, each slide's directives, notes and blocks.
//!
//! The rules are Marpit's (https://marpit.marp.app/markdown, https://marpit.marp.app/directives): a slide ends at a thematic break of the
//! top level (`---`, `***`, `___`), not at the front matter's lines, a line in a code block or a Setext heading's underline; `headingDivider`
//! starts a slide at each heading of that level or higher. An HTML comment of directives (`key: value` lines of known keys) sets them; any
//! other comment is the slide's presenter note.

use ibis_doc_model::marp::MarpHandoutBlock;
use std::ops::Range;

/// The front matter of a Markdown file: its `key: value` lines and where it is.
#[derive(Clone, Debug, Default)]
pub struct FrontMatter {
    pub entries: Vec<(String, String)>,
    /// Nested `brand:` entries inside the front matter (e.g. `primary`, `heading_font`, `logo`).
    pub brand_entries: Vec<(String, String)>,
    /// The front matter with its two `---` lines and the line end after the second.
    pub range: Option<Range<usize>>,
}

impl FrontMatter {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// The lines of `text` with their byte ranges (the line end included).
pub(crate) fn lines(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut out = Vec::new();
    let mut at = 0;
    for piece in text.split_inclusive('\n') {
        let line = piece.trim_end_matches('\n').trim_end_matches('\r');
        out.push((at..at + piece.len(), line));
        at += piece.len();
    }
    out
}

/// The YAML scalar `value` as text: quotes taken off, a comment after it left out.
pub fn scalar(value: &str) -> String {
    let v = value.trim();
    if let Some(inner) = v.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if let Some(inner) = v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    match v.find(" #") {
        Some(at) => v[..at].trim_end().to_string(),
        None => v.to_string(),
    }
}

/// Whether the YAML scalar `value` is the boolean true (YAML 1.2's core schema: `true`, `True`, `TRUE`, not quoted).
pub fn is_yaml_true(value: &str) -> bool {
    matches!(value.trim().split(" #").next().unwrap_or("").trim(), "true" | "True" | "TRUE")
}

/// A `key: value` line of YAML (the key ASCII, as directives are): `None` when the line is not one (a colon must be followed by a space or end the line).
pub(crate) fn key_value(line: &str) -> Option<(&str, &str)> {
    let at = line.find(':')?;
    let (key, rest) = (line[..at].trim(), &line[at + 1..]);
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    Some((key, rest.trim()))
}

/// The front matter of `text` (which starts with it, its byte order mark taken off), if it has one.
pub fn front_matter(text: &str) -> FrontMatter {
    let all = lines(text);
    let Some((first, line)) = all.first() else { return FrontMatter::default() };
    if line.trim_end() != "---" {
        return FrontMatter::default();
    }
    let mut entries = Vec::new();
    let mut brand_entries = Vec::new();
    let mut in_brand = false;
    for (range, line) in &all[1..] {
        if matches!(line.trim_end(), "---" | "...") {
            return FrontMatter { entries, brand_entries, range: Some(first.start..range.end) };
        }
        let indented = line.starts_with([' ', '\t']);
        if !indented {
            in_brand = false;
            if let Some((k, v)) = key_value(line) {
                if k == "brand" && v.is_empty() {
                    in_brand = true;
                }
                entries.push((k.to_string(), v.to_string()));
            }
        } else if in_brand {
            if let Some((k, v)) = key_value(line.trim_start()) {
                brand_entries.push((k.to_string(), scalar(v)));
            }
        }
    }
    FrontMatter::default()
}

/// Parse a standalone brand YAML file (`key: value` lines at the top level or under a `brand:` mapping).
pub fn parse_brand_yaml(text: &str) -> Vec<(String, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    let mut in_brand = false;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || matches!(trimmed, "---" | "...") {
            continue;
        }
        let indented = raw.starts_with([' ', '\t']);
        if !indented {
            in_brand = false;
            if let Some((k, v)) = key_value(raw) {
                if k == "brand" && v.is_empty() {
                    in_brand = true;
                } else {
                    out.push((k.to_string(), scalar(v)));
                }
            }
        } else if in_brand {
            if let Some((k, v)) = key_value(trimmed) {
                out.push((k.to_string(), scalar(v)));
            }
        }
    }
    out
}

/// Maximum size of an external brand YAML file (256 KiB).
#[cfg(not(target_family = "wasm"))]
const MAX_BRAND_YAML_BYTES: u64 = 256 * 1024;

/// Load a relative `.yaml`/`.yml` brand file confined within `base_dir` (rejects absolute paths, `..` traversal, symlinks outside `base_dir`, and oversized files).
#[cfg(not(target_family = "wasm"))]
pub fn load_brand_file(path: &str, base_dir: Option<&std::path::Path>) -> Option<Vec<(String, String)>> {
    let base_dir = base_dir?;
    let clean = path.trim();
    if clean.is_empty() || clean.starts_with("http://") || clean.starts_with("https://") || clean.starts_with("file:") {
        return None;
    }
    let rel = std::path::Path::new(clean);
    if rel.is_absolute() || rel.has_root() {
        return None;
    }
    let ext = rel.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase());
    if !matches!(ext.as_deref(), Some("yaml" | "yml")) {
        return None;
    }
    let canon_base = std::fs::canonicalize(base_dir).ok()?;
    let canon_file = std::fs::canonicalize(base_dir.join(rel)).ok()?;
    if !canon_file.starts_with(&canon_base) {
        return None;
    }
    let meta = std::fs::metadata(&canon_file).ok()?;
    if !meta.is_file() || meta.len() > MAX_BRAND_YAML_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(&canon_file).ok()?;
    Some(parse_brand_yaml(&text))
}

#[cfg(target_family = "wasm")]
pub fn load_brand_file(_path: &str, _base_dir: Option<&std::path::Path>) -> Option<Vec<(String, String)>> {
    None
}

/// The keys Marpit, Marp Core and the deck's own layout read as directives (a comment of other keys is a note). `_` before a local one sets it for its slide only.
pub const DIRECTIVES: &[&str] = &[
    // Global (Marpit, Marp Core).
    "theme", "style", "headingDivider", "size", "math", "title", "description", "author", "image", "keywords", "url", "marp", "lang",
    // Local.
    "paginate", "header", "footer", "class", "backgroundColor", "backgroundImage", "backgroundPosition", "backgroundRepeat", "backgroundSize", "color",
    // ibisOffice's (#404): the slide's layout and brand configuration.
    "layout", "brand",
    // ibisOffice's (#394): the slide's motion (`_animate: bullets | cards | fade`), its transition (`_transition: morph 650ms`) and a chart
    // of its data (`_chart: column "title"`).
    "animate", "transition", "chart",
];

/// The directives a comment's text sets, when every line of it is one (`None`: the comment is a note).
pub(crate) fn directive_comment(body: &str) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (key, value) = key_value(line)?;
        if !DIRECTIVES.contains(&key.trim_start_matches('_')) {
            return None;
        }
        out.push((key.to_string(), scalar(value)));
    }
    (!out.is_empty()).then_some(out)
}

/// Whether `line` is a thematic break (CommonMark 4.1): up to three spaces, then three or more of one of `-`, `*`, `_`, with spaces between.
pub(crate) fn is_thematic_break(line: &str) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return false;
    }
    let rest = line.trim();
    let Some(c) = rest.chars().next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    rest.chars().all(|x| x == c || x == ' ' || x == '\t') && rest.chars().filter(|&x| x == c).count() >= 3
}

/// Whether `line` can underline a Setext heading of level 2 (`-` only) or 1 (`=` only).
fn is_setext_underline(line: &str) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = line.trim();
    indent <= 3 && !rest.is_empty() && (rest.chars().all(|c| c == '-') || rest.chars().all(|c| c == '='))
}

/// The level of an ATX heading line (`# x` … `###### x`).
pub(crate) fn atx_level(line: &str) -> Option<u8> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = line.trim_start();
    let hashes = rest.chars().take_while(|&c| c == '#').count();
    ((1..=6).contains(&hashes) && rest[hashes..].chars().next().is_none_or(|c| c == ' ' || c == '\t')).then_some(hashes as u8)
}

/// A fence's opening (its character and length), if `line` is one.
pub(crate) fn fence_open(line: &str) -> Option<(char, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = line.trim_start();
    let c = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = rest.chars().take_while(|&x| x == c).count();
    (n >= 3 && !(c == '`' && rest[n..].contains('`'))).then_some((c, n))
}

/// Whether `line` closes a code fence opened with `(c, n)`.
pub(crate) fn fence_close(line: &str, c: char, n: usize) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return false;
    }
    let rest = line.trim_start();
    rest.chars().take_while(|&x| x == c).count() >= n && rest.trim_start_matches(c).trim().is_empty()
}

/// Opening fence of a `:::handout` container (`:::` or more colons followed by `handout`), returning the colon count.
pub(crate) fn handout_fence_open(line: &str) -> Option<usize> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = line.trim_start();
    let n = rest.chars().take_while(|&c| c == ':').count();
    if n < 3 {
        return None;
    }
    rest[n..].trim().eq_ignore_ascii_case("handout").then_some(n)
}

/// Closing fence of a `:::handout` container opened with `open_colons` colons (`>= open_colons` colons and optional trailing spaces).
pub(crate) fn handout_fence_close(line: &str, open_colons: usize) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return false;
    }
    let rest = line.trim_start();
    let n = rest.chars().take_while(|&c| c == ':').count();
    n >= open_colons && rest[n..].trim().is_empty()
}

/// Whether `line` starts a list item (`-`, `*`, `+`, `1.`, `1)`).
pub(crate) fn is_list_marker(line: &str) -> bool {
    let rest = line.trim_start();
    if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
        return after.is_empty() || after.starts_with([' ', '\t']);
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && digits <= 9 && rest[digits..].strip_prefix(['.', ')']).is_some_and(|after| after.is_empty() || after.starts_with([' ', '\t']))
}

/// One slide's lines: where they are, and the separator after them.
#[derive(Clone, Debug)]
pub struct SlideText {
    pub range: Range<usize>,
    pub separator: Range<usize>,
}

/// What a line is to the slide cutting.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    /// Nothing open (after a blank line, a heading, a break).
    None,
    /// A paragraph of the top level: a `-` line under it is a Setext underline.
    Paragraph,
    /// Something else (a list, a quote, a table): a `-` line after it is a break.
    Other,
}

/// The slides of the deck `text` (the front matter, `front`, left out). `heading_divider`: the deepest heading that starts a slide (0: none).
pub fn split_slides(text: &str, front: Option<&Range<usize>>, heading_divider: u8) -> Vec<SlideText> {
    let start = front.map_or(0, |r| r.end);
    let all: Vec<(Range<usize>, &str)> = lines(text).into_iter().filter(|(r, _)| r.start >= start).collect();
    let mut slides = Vec::new();
    let mut slide_start = start;
    // Whether the slide has anything in it yet (a heading of the divider starts no new slide before it).
    let mut has_content = false;
    let mut open = Open::None;
    let mut fence: Option<(char, usize)> = None;
    // Active `:::handout` block: `(colon_count, optional_inner_code_fence)`.
    // Lines inside `:::handout` never split slides on `---`, `***`, `___`, or `headingDivider`.
    let mut handout: Option<(usize, Option<(char, usize)>)> = None;
    let mut in_comment = false;
    let mut in_list = false;
    let mut after_blank = true;
    for (range, line) in &all {
        let line = *line;
        if let Some((open_colons, inner_fence)) = &mut handout {
            if let Some((c, n)) = *inner_fence {
                if fence_close(line, c, n) {
                    *inner_fence = None;
                }
            } else if let Some(f) = fence_open(line) {
                *inner_fence = Some(f);
            } else if handout_fence_close(line, *open_colons) {
                handout = None;
            }
            continue;
        }
        if let Some((c, n)) = fence {
            if fence_close(line, c, n) {
                fence = None;
            }
            continue;
        }
        if in_comment {
            if line.contains("-->") {
                in_comment = false;
            }
            continue;
        }
        let blank = line.trim().is_empty();
        if blank {
            open = Open::None;
            after_blank = true;
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if line.trim_start().starts_with("<!--") {
            in_comment = !line.contains("-->");
            open = Open::None;
            after_blank = false;
            continue;
        }
        if let Some(open_colons) = handout_fence_open(line) {
            handout = Some((open_colons, None));
            open = Open::None;
            has_content = true;
            in_list = false;
            after_blank = false;
            continue;
        }
        // A Setext heading's underline is not a break.
        if open == Open::Paragraph && is_setext_underline(line) {
            open = Open::None;
            after_blank = false;
            has_content = true;
            continue;
        }
        if is_thematic_break(line) {
            slides.push(SlideText { range: slide_start..range.start, separator: range.clone() });
            slide_start = range.end;
            has_content = false;
            open = Open::None;
            in_list = false;
            after_blank = true;
            continue;
        }
        if let Some(f) = fence_open(line) {
            fence = Some(f);
            open = Open::None;
            has_content = true;
            after_blank = false;
            continue;
        }
        if let Some(level) = atx_level(line) {
            if heading_divider > 0 && level <= heading_divider && has_content && !in_list {
                slides.push(SlideText { range: slide_start..range.start, separator: range.start..range.start });
                slide_start = range.start;
            }
            open = Open::None;
            has_content = true;
            in_list = false;
            after_blank = false;
            continue;
        }
        if is_list_marker(line) && indent <= 3 {
            in_list = true;
            open = Open::Other;
        } else if line.trim_start().starts_with('>') || line.trim_start().starts_with('|') {
            open = Open::Other;
        } else if indent >= 4 && (after_blank && open == Open::None) && !in_list {
            // An indented code block.
            open = Open::None;
        } else if in_list && (indent >= 2 || !after_blank) {
            open = Open::Other;
        } else if open == Open::None || open == Open::Paragraph {
            in_list = false;
            open = Open::Paragraph;
        }
        has_content = true;
        after_blank = false;
    }
    slides.push(SlideText { range: slide_start..text.len(), separator: text.len()..text.len() });
    // A Setext heading (level 1 or 2) starts a slide of the divider too: it is found when the blocks are read (a rare case); the cutting above
    // does not split at it.
    slides
}

/// A piece of inline text with its format.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
    /// `$…$`: a formula in the line (#394), its text the TeX between the dollars.
    pub math: bool,
}

/// An image of the slide (`![alt](src)`), with Marp's keywords of its alt text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub alt: String,
    pub src: String,
    /// `bg`: the slide's background.
    pub background: bool,
    /// `bg left:40%` / `bg right`: the background takes that side, this share of the slide (0 to 1).
    pub split: Option<(Side, f64)>,
    /// `w:200px` / `width:…`, `h:` / `height:` in px.
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// A block of a slide.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading { level: u8, inlines: Vec<Inline> },
    Paragraph(Vec<Inline>),
    /// A list's items: (depth from 0, the number of an ordered item, its text).
    List(Vec<(u8, Option<u32>, Vec<Inline>)>),
    Code { language: String, text: String },
    /// A table: the alignment of each column (`Some('l' | 'c' | 'r')`) and the rows, the first the header.
    Table { align: Vec<Option<char>>, rows: Vec<Vec<Vec<Inline>>> },
    Quote(Vec<Vec<Inline>>),
    Images(Vec<Image>),
    /// Explicit column/card break (`<!-- split -->` or `<!-- column -->`) for multi-column/comparison layouts (#404 stage 2).
    ColumnBreak,
    /// `$$ … $$`: a display formula (#394), the TeX between the marks.
    Math(String),
}

/// A slide read: its directives (in order), notes, handout blocks, and slide blocks.
#[derive(Clone, Debug, Default)]
pub struct SlideContent {
    pub directives: Vec<(String, String)>,
    pub notes: Vec<String>,
    pub handouts: Vec<MarpHandoutBlock>,
    pub blocks: Vec<Block>,
}

/// The blocks, directives and notes of one slide's text.
pub fn read_slide(text: &str) -> SlideContent {
    let mut content = SlideContent::default();
    let all: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let mut i = 0;
    let mut paragraph: Vec<&str> = Vec::new();
    let flush = |paragraph: &mut Vec<&str>, blocks: &mut Vec<Block>| {
        if paragraph.is_empty() {
            return;
        }
        let joined = paragraph.iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
        paragraph.clear();
        blocks.push(paragraph_block(&joined));
    };
    while i < all.len() {
        let line = all[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut content.blocks);
            i += 1;
            continue;
        }
        // An HTML comment: directives or a note.
        if trimmed.starts_with("<!--") {
            flush(&mut paragraph, &mut content.blocks);
            let mut body = String::new();
            let mut rest = trimmed.trim_start_matches("<!--").to_string();
            loop {
                if let Some(end) = rest.find("-->") {
                    body.push_str(&rest[..end]);
                    break;
                }
                body.push_str(&rest);
                body.push('\n');
                i += 1;
                if i >= all.len() {
                    break;
                }
                rest = all[i].to_string();
            }
            i += 1;
            if matches!(body.trim().to_ascii_lowercase().as_str(), "split" | "column") {
                content.blocks.push(Block::ColumnBreak);
                continue;
            }
            match directive_comment(&body) {
                Some(directives) => content.directives.extend(directives),
                None => {
                    let note = body.trim();
                    if !note.is_empty() {
                        content.notes.push(note.to_string());
                    }
                }
            }
            continue;
        }
        if let Some(open_colons) = handout_fence_open(line) {
            flush(&mut paragraph, &mut content.blocks);
            let mut raw_lines = vec![line.to_string()];
            let mut body_lines: Vec<&str> = Vec::new();
            let mut inner_fence: Option<(char, usize)> = None;
            let mut closed = false;
            i += 1;
            while i < all.len() {
                let l = all[i];
                if let Some((c, n)) = inner_fence {
                    if fence_close(l, c, n) {
                        inner_fence = None;
                    }
                    raw_lines.push(l.to_string());
                    body_lines.push(l);
                    i += 1;
                    continue;
                }
                if let Some(f) = fence_open(l) {
                    inner_fence = Some(f);
                    raw_lines.push(l.to_string());
                    body_lines.push(l);
                    i += 1;
                    continue;
                }
                if handout_fence_close(l, open_colons) {
                    raw_lines.push(l.to_string());
                    closed = true;
                    i += 1;
                    break;
                }
                raw_lines.push(l.to_string());
                body_lines.push(l);
                i += 1;
            }
            if !closed {
                raw_lines.push(":".repeat(open_colons));
            }
            let body = body_lines.join("\n").trim().to_string();
            content.handouts.push(MarpHandoutBlock { raw: raw_lines.join("\n"), body });
            continue;
        }
        if paragraph.is_empty() && trimmed.starts_with("$$") {
            // A display formula (#394): `$$` alone on its lines round the TeX, or `$$ … $$` on one line.
            let first = trimmed[2..].trim();
            if let Some(inner) = first.strip_suffix("$$") {
                content.blocks.push(Block::Math(inner.trim().to_string()));
                i += 1;
                continue;
            }
            let mut tex = vec![first];
            let mut j = i + 1;
            let mut closed = false;
            while j < all.len() {
                let l = all[j].trim();
                if let Some(before) = l.strip_suffix("$$") {
                    tex.push(before.trim());
                    closed = true;
                    break;
                }
                tex.push(l);
                j += 1;
            }
            if closed {
                let text = tex.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                content.blocks.push(Block::Math(text));
                i = j + 1;
                continue;
            }
        }
        if let Some((c, n)) = fence_open(line) {
            flush(&mut paragraph, &mut content.blocks);
            let language = line.trim_start()[n..].trim().split_whitespace().next().unwrap_or("").to_string();
            let mut code = Vec::new();
            i += 1;
            while i < all.len() {
                if fence_close(all[i], c, n) {
                    break;
                }
                code.push(all[i]);
                i += 1;
            }
            i += 1;
            content.blocks.push(Block::Code { language, text: code.join("\n") });
            continue;
        }
        if let Some(level) = atx_level(line) {
            flush(&mut paragraph, &mut content.blocks);
            let body = trimmed[level as usize..].trim();
            let body = body.trim_end_matches('#').trim_end();
            content.blocks.push(Block::Heading { level, inlines: inlines(body) });
            i += 1;
            continue;
        }
        if !paragraph.is_empty() && is_setext_underline(line) {
            let level = if trimmed.starts_with('=') { 1 } else { 2 };
            let joined = paragraph.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
            paragraph.clear();
            content.blocks.push(Block::Heading { level, inlines: inlines(&joined) });
            i += 1;
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if paragraph.is_empty() && indent >= 4 {
            // An indented code block.
            let mut code = Vec::new();
            while i < all.len() && (all[i].trim().is_empty() || all[i].starts_with("    ") || all[i].starts_with('\t')) {
                code.push(all[i].strip_prefix("    ").or_else(|| all[i].strip_prefix('\t')).unwrap_or(""));
                i += 1;
            }
            while code.last().is_some_and(|l| l.trim().is_empty()) {
                code.pop();
            }
            content.blocks.push(Block::Code { language: String::new(), text: code.join("\n") });
            continue;
        }
        if paragraph.is_empty() && is_list_marker(line) {
            let mut items: Vec<(u8, Option<u32>, Vec<Inline>)> = Vec::new();
            let mut indents: Vec<usize> = Vec::new();
            let mut current: Option<(u8, Option<u32>, String)> = None;
            while i < all.len() {
                let l = all[i];
                if l.trim().is_empty() {
                    // A blank line ends the list unless the next line goes on with it.
                    let next = all.get(i + 1).copied().unwrap_or("");
                    if !(is_list_marker(next) || (next.starts_with("  ") && !next.trim().is_empty())) {
                        break;
                    }
                    i += 1;
                    continue;
                }
                let ind = l.len() - l.trim_start_matches(' ').len();
                if is_list_marker(l) {
                    if let Some((d, n, t)) = current.take() {
                        items.push((d, n, inlines(&t)));
                    }
                    while indents.last().is_some_and(|&x| x > ind) {
                        indents.pop();
                    }
                    if indents.last() != Some(&ind) {
                        indents.push(ind);
                    }
                    let depth = (indents.len() - 1).min(8) as u8;
                    let rest = l.trim_start();
                    let (number, text) = if rest.starts_with(['-', '*', '+']) {
                        (None, rest[1..].trim())
                    } else {
                        let digits = rest.chars().take_while(char::is_ascii_digit).count();
                        (rest[..digits].parse().ok(), rest[digits + 1..].trim())
                    };
                    current = Some((depth, number, text.to_string()));
                } else if let Some((_, _, t)) = current.as_mut() {
                    if is_thematic_break(l) || atx_level(l).is_some() || fence_open(l).is_some() {
                        break;
                    }
                    t.push(' ');
                    t.push_str(l.trim());
                } else {
                    break;
                }
                i += 1;
            }
            if let Some((d, n, t)) = current.take() {
                items.push((d, n, inlines(&t)));
            }
            content.blocks.push(Block::List(items));
            continue;
        }
        if paragraph.is_empty() && trimmed.starts_with('>') {
            let mut quote = Vec::new();
            while i < all.len() && all[i].trim_start().starts_with('>') {
                let body = all[i].trim_start()[1..].trim();
                // (A break inside a quote is a line of it, as the slide cutting leaves it.)
                if !body.is_empty() && !is_thematic_break(body) {
                    quote.push(inlines(body));
                }
                i += 1;
            }
            content.blocks.push(Block::Quote(quote));
            continue;
        }
        if paragraph.is_empty() && trimmed.starts_with('|') && all.get(i + 1).is_some_and(|n| is_table_separator(n)) {
            let header = table_cells(trimmed);
            let align = table_cells(all[i + 1].trim())
                .iter()
                .map(|c| {
                    let c = c.trim();
                    match (c.starts_with(':'), c.ends_with(':')) {
                        (true, true) => Some('c'),
                        (false, true) => Some('r'),
                        (true, false) => Some('l'),
                        _ => None,
                    }
                })
                .collect::<Vec<_>>();
            let mut rows = vec![header.iter().map(|c| inlines(c)).collect::<Vec<_>>()];
            i += 2;
            while i < all.len() && all[i].trim().starts_with('|') {
                rows.push(table_cells(all[i].trim()).iter().map(|c| inlines(c)).collect());
                i += 1;
            }
            let columns = align.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
            for row in &mut rows {
                row.resize(columns, Vec::new());
            }
            let mut align = align;
            align.resize(columns, None);
            content.blocks.push(Block::Table { align, rows });
            continue;
        }
        paragraph.push(line);
        i += 1;
    }
    flush(&mut paragraph, &mut content.blocks);
    content
}

fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    t.contains('-') && t.contains('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn table_cells(line: &str) -> Vec<String> {
    let t = line.trim().trim_start_matches('|');
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => cells.push(std::mem::take(&mut cell).trim().to_string()),
            _ => cell.push(c),
        }
    }
    cells.push(cell.trim().to_string());
    cells
}

/// A paragraph's text as a block: a paragraph of images only is the images.
fn paragraph_block(text: &str) -> Block {
    let mut images = Vec::new();
    let mut rest = text.trim();
    while let Some(after) = rest.strip_prefix("![") {
        let Some((image, tail)) = image_at(after) else { break };
        images.push(image);
        rest = tail.trim_start();
    }
    if !images.is_empty() && rest.is_empty() {
        return Block::Images(images);
    }
    Block::Paragraph(inlines(text))
}

/// The image `![…](…)` whose text starts `after` (past its `![`), and the text after it.
fn image_at(after: &str) -> Option<(Image, &str)> {
    let close = after.find("](")?;
    let alt = &after[..close];
    let rest = &after[close + 2..];
    let end = rest.find(')')?;
    let src = rest[..end].trim();
    let src = src.split_once(" \"").map_or(src, |(s, _)| s).trim_matches(['<', '>']);
    let mut image = Image { src: src.to_string(), ..Default::default() };
    let mut words = Vec::new();
    for word in alt.split_whitespace() {
        let (key, value) = word.split_once(':').unwrap_or((word, ""));
        match key {
            "bg" if value.is_empty() => image.background = true,
            "left" | "right" if image.background => {
                let share = value.strip_suffix('%').and_then(|v| v.parse::<f64>().ok()).map_or(0.5, |p| p / 100.0);
                image.split = Some((if key == "left" { Side::Left } else { Side::Right }, share.clamp(0.0, 1.0)));
            }
            "w" | "width" => image.width = px(value),
            "h" | "height" => image.height = px(value),
            "contain" | "cover" | "fit" | "auto" if image.background => {}
            _ => words.push(word),
        }
    }
    image.alt = words.join(" ");
    Some((image, &rest[end + 1..]))
}

/// A length of CSS in px (`200px`, `200`; `cm`, `mm`, `in`, `pt` turned to px at 96 to the inch).
fn px(value: &str) -> Option<f64> {
    let v = value.trim();
    let split = v.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(v.len());
    let n: f64 = v[..split].parse().ok()?;
    Some(match &v[split..] {
        "" | "px" => n,
        "pt" => n * 96.0 / 72.0,
        "in" => n * 96.0,
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        _ => return None,
    })
}

/// The inline text of a line (or lines joined by `\n`, kept as line breaks): emphasis, code, links and strikes.
pub fn inlines(text: &str) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    parse_inlines(text, &Inline::default(), &mut out, 0);
    // Pieces of one format are one.
    let mut merged: Vec<Inline> = Vec::new();
    for piece in out.into_iter().filter(|p| !p.text.is_empty()) {
        match merged.last_mut() {
            Some(last) if Inline { text: String::new(), ..last.clone() } == Inline { text: String::new(), ..piece.clone() } => last.text.push_str(&piece.text),
            _ => merged.push(piece),
        }
    }
    merged
}

/// `text`'s pieces in `format` and what its marks add to it; a link or an emphasis inside another `depth` deep. Past
/// `ibis_doc_model::MAX_INLINE_NESTING` the text is taken as it is written (a hostile file nests without end: #351).
fn parse_inlines(text: &str, format: &Inline, out: &mut Vec<Inline>, depth: usize) {
    let push = |out: &mut Vec<Inline>, s: &str, f: &Inline| out.push(Inline { text: s.to_string(), ..f.clone() });
    if depth >= ibis_doc_model::MAX_INLINE_NESTING {
        push(out, text, format);
        return;
    }
    let mut plain = String::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or(' ');
        if c == '\\' && rest.len() > 1 {
            let next = rest[1..].chars().next().unwrap_or(' ');
            if next.is_ascii_punctuation() {
                plain.push(next);
                i += 1 + next.len_utf8();
                continue;
            }
        }
        if c == '`' {
            let ticks = rest.chars().take_while(|&x| x == '`').count();
            let fence = &rest[..ticks];
            if let Some(end) = rest[ticks..].find(fence) {
                push(out, &std::mem::take(&mut plain), format);
                let code = rest[ticks..ticks + end].trim();
                push(out, code, &Inline { code: true, ..format.clone() });
                i += ticks + end + ticks;
                continue;
            }
        }
        if c == '$' && let Some(len) = inline_math(rest) {
            push(out, &std::mem::take(&mut plain), format);
            push(out, &rest[1..len - 1], &Inline { math: true, ..format.clone() });
            i += len;
            continue;
        }
        if c == '[' && let Some(close) = matching_bracket(rest) && rest[close + 1..].starts_with('(') && let Some(end) = rest[close + 2..].find(')') {
            push(out, &std::mem::take(&mut plain), format);
            let url = rest[close + 2..close + 2 + end].trim().split_once(" \"").map_or_else(|| rest[close + 2..close + 2 + end].trim(), |(u, _)| u).to_string();
            parse_inlines(&rest[1..close], &Inline { link: Some(url), ..format.clone() }, out, depth + 1);
            i += close + 2 + end + 1;
            continue;
        }
        if c == '!' && rest.starts_with("![") && let Some((image, tail)) = image_at(&rest[2..]) {
            // An image among the text is shown as its alt text.
            push(out, &std::mem::take(&mut plain), format);
            push(out, &image.alt, format);
            i = text.len() - tail.len();
            continue;
        }
        for (mark, kind) in [("**", 0), ("__", 0), ("~~", 2), ("*", 1), ("_", 1)] {
            if rest.starts_with(mark) {
                // `_` emphasis only at the start of a word (snake_case stays).
                if mark.starts_with('_') && i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
                    continue;
                }
                let after = &rest[mark.len()..];
                if after.starts_with(' ') || after.is_empty() {
                    continue;
                }
                if let Some(end) = find_closing(after, mark) {
                    push(out, &std::mem::take(&mut plain), format);
                    let inner = match kind {
                        0 => Inline { bold: true, ..format.clone() },
                        1 => Inline { italic: true, ..format.clone() },
                        _ => Inline { strike: true, ..format.clone() },
                    };
                    parse_inlines(&after[..end], &inner, out, depth + 1);
                    i += mark.len() + end + mark.len();
                    break;
                }
            }
        }
        if i < text.len() && text[i..].as_ptr() == rest.as_ptr() {
            if rest.starts_with("<br>") || rest.starts_with("<br/>") || rest.starts_with("<br />") {
                plain.push('\n');
                i += rest.find('>').map_or(1, |e| e + 1);
                continue;
            }
            plain.push(c);
            i += c.len_utf8();
        }
    }
    push(out, &plain, format);
}

/// The length of the formula `$…$` at the start of `s` (both dollars in), as Pandoc and Marp's KaTeX read one: no space just inside either
/// dollar, no digit just after the closing one (so `$5 and $10` is text), on one line, not `$$`.
fn inline_math(s: &str) -> Option<usize> {
    let body = s.strip_prefix('$')?;
    if body.starts_with(['$', ' ', '\t', '\n']) || body.is_empty() {
        return None;
    }
    let mut from = 0;
    while let Some(at) = body[from..].find('$').map(|a| a + from) {
        let inner = &body[..at];
        if inner.contains('\n') {
            return None;
        }
        let escaped = inner.ends_with('\\');
        let after_digit = body[at + 1..].starts_with(|c: char| c.is_ascii_digit());
        if !escaped && !inner.ends_with([' ', '\t']) && !after_digit && !inner.is_empty() {
            return Some(at + 2);
        }
        from = at + 1;
    }
    None
}

/// Where the `]` that closes the `[` at the start of `s` is.
fn matching_bracket(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Where `mark` closes emphasis in `s` (not after a space; `*` not as a part of `**`).
fn find_closing(s: &str, mark: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = s[from..].find(mark).map(|a| a + from) {
        let before_space = s[..at].ends_with(' ');
        let doubled = mark.len() == 1 && (s[at + 1..].starts_with(mark) || s[..at].ends_with(mark));
        if at > 0 && !before_space && !doubled {
            return Some(at);
        }
        from = at + mark.len().max(if doubled { 2 } else { 1 });
        if from >= s.len() {
            return None;
        }
    }
    None
}
