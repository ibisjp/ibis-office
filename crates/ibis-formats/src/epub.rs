// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Read reflowable EPUB 3 into the editable document model through Markdown (GitHub issue #376).
//!
//! Written by masanork (sorane-dev/docs cd9953f2, under the ibisOffice CLA) and modified by ibis inc.: fitted to this tree's Markdown (no section,
//! nested-table or cell-bookmark markers: chapters of another writing direction become sections of the model after the Markdown is read, a table in a
//! cell becomes its text, a link into a cell goes to its table); EPUB 2 read the same way; a package without `META-INF/container.xml` read by its one
//! `.opf`; spine items with `linear="no"` put after the others; the navigation document left out of the text; an encrypted text and a fixed layout
//! refused with messages the window translates; limits of the package (`MAX_PART`, `MAX_TOTAL`, `MAX_SPINE`, `MAX_NODES`). Test design:
//! `tasks/doc/test-design/issue-376-epub.md`. The specification read: W3C EPUB 3.3 and EPUB Reading Systems 3.3.

use std::collections::HashMap;
use std::fmt::Write;

use base64::{Engine, engine::general_purpose::STANDARD};
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use roxmltree::{Document, Node, NodeId, ParsingOptions};

use crate::{Error, Opened, zip::Archive};

const EPUB: &str = "http://www.idpf.org/2007/ops";
/// The most one part (an XHTML chapter, the package document, a picture) may expand to.
const MAX_XML: usize = 64 * 1024 * 1024;
/// The most the parts read may expand to together. The pictures are carried into the Markdown as base64 (a third larger) and the model holds them
/// again, so the memory used is about three times this; the zip reader's own limit (20 times the file, `crate::zip::Archive`) applies first.
const MAX_TOTAL: usize = 256 * 1024 * 1024;
/// The most chapters (spine items) read.
const MAX_SPINE: usize = 10_000;
/// The most XML nodes of one part (roxmltree's limit, which also stops entities expanding without end).
const MAX_NODES: u32 = 4_000_000;
/// The most levels elements may nest (D7: 1,000; roxmltree parses them by recursion, and 1,000 fit in a thread of 1 MiB).
const MAX_DEPTH: usize = 1_000;
/// The most pixels of a picture taken in (D7: 100 million, 400 MB as 32-bit pixels when drawn); a bigger one is left out, its alternative text kept.
const MAX_PIXELS: u64 = 100_000_000;

/// A WebP picture as PNG (a .docx holds no WebP), or `None` when it cannot be read or is larger than `MAX_PIXELS` (checked from its
/// header before it is decoded).
fn webp_as_png(data: &[u8]) -> Option<Vec<u8>> {
    use image::ImageDecoder as _;
    let decoder = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(data)).ok()?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    let picture = image::DynamicImage::from_decoder(decoder).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// The start of the error for a fixed-layout EPUB (the window says it in its language: `fixed_layout::readable`).
pub const FIXED_LAYOUT_ERROR: &str = "a fixed-layout EPUB";
/// The start of the error for an EPUB whose text is encrypted (DRM).
pub const ENCRYPTED_ERROR: &str = "an encrypted (DRM-protected) EPUB";

/// Whether `extension` (without the dot) is an EPUB's.
pub fn is_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case("epub")
}

/// Whether `data` is an EPUB by its content, whatever its name (#376, D8): a ZIP whose `mimetype` says `application/epub+zip`. OCF puts it first and
/// stored, with no extra field (the quick check); a package that put it elsewhere is still one.
pub fn is_epub(data: &[u8]) -> bool {
    if !data.starts_with(b"PK\x03\x04") {
        return false;
    }
    data.get(30..58) == Some(b"mimetypeapplication/epub+zip")
        || Archive::new(data).ok().and_then(|zip| zip.read_bounded("mimetype", 64).ok().flatten()).is_some_and(|m| m.trim_ascii() == b"application/epub+zip")
}

pub fn open(data: &[u8]) -> Result<Opened, Error> {
    // The editable source is DOCX, so Save As cannot overwrite the EPUB.
    crate::open(to_docx(data)?)
}

pub fn to_docx(data: &[u8]) -> Result<Vec<u8>, Error> {
    let book = read_book(data)?;
    let mut opened = crate::markdown::open_markdown(book.markdown.into_bytes())?;
    apply_directions(&mut opened.presentation, &book.directions);
    opened.source.save(&opened.presentation, crate::SaveOptions::default())
}

/// The writing directions of the chapters: the bookmark at the start of each chapter, and whether it is vertical.
type Directions = Vec<(String, bool)>;

struct Book {
    markdown: String,
    directions: Directions,
}

/// The model the Markdown read, finished: the place of a chapter, a table or a block with an id (a paragraph of one zero-width space that holds its
/// bookmark, as the Markdown has no bookmark without a paragraph) is the paragraph after it, its bookmark moved there, so that the book has no empty
/// paragraph of its own; one before a table stays. Then a section for each run of chapters of one writing direction (the Markdown read has one
/// direction for the whole document): the paragraph before the chapter that turns ends a section of the direction before, on its own page; the last
/// run's direction is the document's.
fn apply_directions(presentation: &mut ibis_doc_model::Presentation, directions: &Directions) {
    use ibis_doc_model::{Block, CellDirection, SectionBreak, SectionSetup};
    let Some(flow) = presentation.flow.as_mut() else { return };
    let doc = std::sync::Arc::make_mut(flow);
    for i in (0..doc.body.len().saturating_sub(1)).rev() {
        let is_place = matches!(&doc.body[i], Block::Paragraph(p) if !p.bookmarks.is_empty() && p.text() == "\u{200b}");
        if is_place && matches!(doc.body[i + 1], Block::Paragraph(_)) {
            // The paragraph after takes the place's id (the saving keeps the blocks by id: the first is the new document's own paragraph).
            let Block::Paragraph(mut next) = doc.body.remove(i + 1) else { unreachable!() };
            if let Block::Paragraph(place) = &mut doc.body[i] {
                next.id = place.id;
                next.bookmarks.splice(0..0, std::mem::take(&mut place.bookmarks));
            }
            doc.body[i] = Block::Paragraph(next);
        }
    }
    let direction = |vertical: bool| if vertical { CellDirection::TbRl } else { CellDirection::LrTb };
    let page = doc.page.clone();
    let Some(first) = directions.first() else { return refresh_pages(presentation) };
    let mut current = first.1;
    for (anchor, vertical) in &directions[1..] {
        if *vertical == current {
            continue;
        }
        let Some(at) = doc.body.iter().position(|b| matches!(b, Block::Paragraph(p) if p.bookmarks.iter().any(|m| m == anchor))) else { continue };
        if let Some(Block::Paragraph(end)) = at.checked_sub(1).and_then(|i| doc.body.get_mut(i)) {
            end.section_break = SectionBreak::NextPage;
            let mut setup = SectionSetup { page: page.clone(), ..Default::default() };
            setup.page.direction = direction(current);
            end.section = Some(std::sync::Arc::new(setup));
        }
        current = *vertical;
    }
    doc.page.direction = direction(current);
    refresh_pages(presentation);
}

/// The pages of the presentation show the finished flow.
fn refresh_pages(presentation: &mut ibis_doc_model::Presentation) {
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            if let ibis_doc_model::ShapeKind::Page { document, .. } = &mut shape.kind {
                *document = presentation.flow.clone().unwrap();
            }
        }
    }
}

/// Whether the elements of `text` nest deeper than `limit` (roxmltree parses by recursion: 100,000 levels overflow any stack). A scan of the tags
/// that skips comments, CDATA, declarations, processing instructions and quoted attribute values.
fn nests_deeper_than(text: &str, limit: usize) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    let skip_to = |from: usize, end: &str| text[from..].find(end).map_or(bytes.len(), |at| from + at + end.len());
    while let Some(at) = text[i..].find('<') {
        let start = i + at;
        let rest = &text[start..];
        if rest.starts_with("<!--") {
            i = skip_to(start, "-->");
        } else if rest.starts_with("<![CDATA[") {
            i = skip_to(start, "]]>");
        } else if rest.starts_with("<?") {
            i = skip_to(start, "?>");
        } else if rest.starts_with("<!") {
            i = skip_to(start, ">");
        } else {
            // The tag's end, past quoted attribute values.
            let mut j = start + 1;
            let mut quote = None;
            while j < bytes.len() {
                match (quote, bytes[j]) {
                    (Some(q), c) if c == q => quote = None,
                    (None, b'"' | b'\'') => quote = Some(bytes[j]),
                    (None, b'>') => break,
                    _ => {}
                }
                j += 1;
            }
            if rest.starts_with("</") {
                depth = depth.saturating_sub(1);
            } else if j > start && bytes.get(j - 1) != Some(&b'/') {
                depth += 1;
                if depth > limit {
                    return true;
                }
            }
            i = j + 1;
        }
        if i >= bytes.len() {
            break;
        }
    }
    false
}

fn xml(text: &str) -> Result<Document<'_>, Error> {
    if nests_deeper_than(text, MAX_DEPTH) {
        return Err(Error::new("EPUB XML nests too deeply"));
    }
    Document::parse_with_options(
        text.trim_start_matches('\u{feff}'),
        ParsingOptions {
            nodes_limit: MAX_NODES,
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|error| Error::new(format!("Invalid EPUB XML: {error}")))
}

fn part(zip: &Archive<'_>, name: &str, remaining: &mut usize) -> Result<String, Error> {
    let bytes = zip
        .read_bounded(name, MAX_XML.min(*remaining))?
        .ok_or_else(|| Error::new(format!("Missing EPUB part {name}")))?;
    *remaining -= bytes.len();
    String::from_utf8(bytes).map_err(|_| Error::new("EPUB XML must be UTF-8"))
}

fn local_target(base: &str, href: &str) -> Option<(String, String)> {
    let (path, fragment) = href.split_once('#').unwrap_or((href, ""));
    let path = percent_decode_str(path).decode_utf8().ok()?;
    let fragment = percent_decode_str(fragment)
        .decode_utf8()
        .ok()?
        .into_owned();
    if path.is_empty() {
        return Some((base.to_owned(), fragment));
    }
    if path.starts_with('/') || path.contains([':', '\\', '?', '\0']) {
        return None;
    }
    let mut parts: Vec<_> = base
        .rsplit_once('/')
        .map_or(Vec::new(), |(dir, _)| dir.split('/').collect());
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(component),
        }
    }
    Some((parts.join("/"), fragment))
}

fn named(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

fn epub_type(node: Node<'_, '_>, kind: &str) -> bool {
    node.attribute((EPUB, "type"))
        .is_some_and(|types| types.split_ascii_whitespace().any(|t| t == kind))
}

fn note(node: Node<'_, '_>) -> bool {
    epub_type(node, "footnote")
        || epub_type(node, "endnote")
        || matches!(node.attribute("role"), Some("doc-footnote" | "doc-endnote"))
}

fn plain(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .collect::<String>()
}

fn writing_mode(declarations: &str) -> Option<bool> {
    declarations
        .split(';')
        .filter_map(|decl| {
            let (name, value) = decl.split_once(':')?;
            if !matches!(
                name.trim(),
                "writing-mode" | "-epub-writing-mode" | "-webkit-writing-mode"
            ) {
                return None;
            }
            match value.split('!').next()?.trim() {
                "vertical-rl" | "tb-rl" => Some(true),
                "horizontal-tb" | "vertical-lr" => Some(false),
                _ => None,
            }
        })
        .last()
}

// Recognize explicit root writing mode without applying a general CSS cascade.
fn root_css_mode(mut css: &str) -> Option<bool> {
    let mut clean = String::new();
    while let Some((before, comment)) = css.split_once("/*") {
        clean.push_str(before);
        css = comment.split_once("*/")?.1;
    }
    clean.push_str(css);
    if clean.contains("@media") || clean.contains("@supports") || clean.contains("@import") {
        return None;
    }
    clean
        .split('}')
        .filter_map(|rule| {
            let (selector, declarations) = rule.split_once('{')?;
            let selector = selector.rsplit(';').next()?.trim();
            if selector
                .split(',')
                .any(|s| matches!(s.trim(), "html" | "body" | ":root"))
            {
                writing_mode(declarations)
            } else {
                None
            }
        })
        .last()
}

fn chapter_writing_modes(
    zip: &Archive<'_>,
    chapters: &[(String, String)],
    docs: &[Document<'_>],
    remaining: &mut usize,
) -> Vec<Option<bool>> {
    let mut styles = HashMap::new();
    chapters
        .iter()
        .zip(docs)
        .map(|((path, _), doc)| {
            let mut mode = None;
            for node in doc.descendants().filter(Node::is_element) {
                let candidate = match node.tag_name().name() {
                    "link"
                        if node
                            .attribute("rel")
                            .is_some_and(|rel| rel.eq_ignore_ascii_case("stylesheet"))
                            && node
                                .attribute("media")
                                .is_none_or(|media| matches!(media.trim(), "" | "all")) =>
                    {
                        node.attribute("href")
                            .and_then(|href| local_target(path, href))
                            .and_then(|(part_name, _)| {
                                *styles.entry(part_name.clone()).or_insert_with(|| {
                                    part(zip, &part_name, remaining)
                                        .ok()
                                        .and_then(|css| root_css_mode(&css))
                                })
                            })
                    }
                    "style" if node.attribute("media").is_none() => {
                        node.text().and_then(root_css_mode)
                    }
                    _ => None,
                };
                mode = candidate.or(mode);
            }
            for node in doc
                .descendants()
                .filter(|n| named(*n, "html") || named(*n, "body"))
            {
                mode = node.attribute("style").and_then(writing_mode).or(mode);
            }
            mode
        })
        .collect()
}

// limit-ok: sized by text already read, within MAX_XML a part and MAX_TOTAL in all
fn escape_table_pipes(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut backslashes = 0;
    for ch in text.chars() {
        if ch == '|' && backslashes % 2 == 0 {
            result.push('\\');
        }
        result.push(ch);
        if ch == '\\' {
            backslashes += 1;
        } else {
            backslashes = 0;
        }
    }
    result
}

// limit-ok: sized by text already read, within MAX_XML a part and MAX_TOTAL in all
fn escaped(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !space {
                result.push(' ');
            }
            space = true;
        } else {
            if matches!(
                ch,
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '{' | '}' | '#' | '~'
            ) {
                result.push('\\');
            }
            result.push(ch);
            space = false;
        }
    }
    result
}

type Target = (String, String);

/// The size of a picture in CSS pixels (96 to the inch): the `width` and `height` the `img` gives, the one it does not give from the picture's own proportion,
/// else the picture's own size; made smaller to the width of the text (5 inches, the width the Markdown gives a picture of its own size) and larger to 10
/// points on its shorter side (the least the Markdown gives), both keeping the proportion (#376, R4). `None` when nothing tells the size.
fn picture_size(node: Node<'_, '_>, natural: Option<(u32, u32)>) -> Option<(f64, f64)> {
    const WIDEST: f64 = 5.0 * 96.0;
    const LEAST: f64 = 10.0 * 96.0 / 72.0;
    let given = |name| node.attribute(name).and_then(|value| value.trim().trim_end_matches("px").parse::<f64>().ok()).filter(|v| *v >= 1.0 && v.is_finite());
    let ratio = natural.filter(|(w, h)| *w > 0 && *h > 0).map(|(w, h)| f64::from(h) / f64::from(w));
    let (mut w, mut h) = match (given("width"), given("height"), ratio) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some(r)) => (w, w * r),
        (None, Some(h), Some(r)) => (h / r, h),
        (None, None, Some(_)) => natural.map(|(w, h)| (f64::from(w), f64::from(h)))?,
        _ => return None,
    };
    if w > WIDEST {
        h *= WIDEST / w;
        w = WIDEST;
    }
    let short = w.min(h);
    if short < LEAST {
        w *= LEAST / short;
        h *= LEAST / short;
    }
    Some((w, h))
}

struct Renderer<'a> {
    zip: &'a Archive<'a>,
    anchors: HashMap<Target, String>,
    notes: HashMap<Target, usize>,
    block_anchors: HashMap<(String, NodeId), String>,
    /// Each picture read: its data URI and its size in pixels (when its header says it).
    images: HashMap<String, Option<(String, Option<(u32, u32)>)>>,
    remaining: usize,
}

impl Renderer<'_> {
    fn anchor(&self, node: Node<'_, '_>, path: &str) -> Option<&str> {
        self.block_anchors
            .get(&(path.into(), node.id()))
            .map(String::as_str)
    }

    fn table_cell(&mut self, cell: Node<'_, '_>, path: &str, depth: usize) -> String {
        let mut result = String::new();
        for child in cell.children() {
            if named(child, "table") {
                // A table in a cell: its rows as lines of the cell, the cells of a row apart by " / " (this tree's Markdown has no table in a cell).
                for row in child.descendants().filter(|n| named(*n, "tr")) {
                    let cells: Vec<String> = row
                        .children()
                        .filter(|n| named(*n, "th") || named(*n, "td"))
                        .map(|cell| self.children(cell, path, depth + 1).split_whitespace().collect::<Vec<_>>().join(" "))
                        .collect();
                    let _ = writeln!(result, "\n{}", escape_table_pipes(&cells.join(" / ")));
                }
            } else {
                result.push_str(&escape_table_pipes(&self.render(child, path, depth + 1)));
            }
        }
        result
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("<br>")
    }

    fn table(
        &mut self,
        table: Node<'_, '_>,
        path: &str,
        depth: usize,
        nested: bool,
    ) -> Option<String> {
        let rows: Vec<_> = table
            .children()
            .flat_map(|node| {
                if matches!(node.tag_name().name(), "thead" | "tbody" | "tfoot") {
                    node.children().collect()
                } else {
                    vec![node]
                }
            })
            .filter(|node| named(*node, "tr"))
            .take(1025)
            .collect();
        if rows.is_empty() || rows.len() > 1024 {
            return None;
        }
        let mut grid = vec![Vec::<Option<String>>::new(); rows.len()];
        for (r, row) in rows.iter().enumerate() {
            let mut c = 0;
            for cell in row
                .children()
                .filter(|n| named(*n, "th") || named(*n, "td"))
            {
                while grid[r].get(c).is_some_and(Option::is_some) {
                    c += 1;
                }
                let span = |attr| {
                    cell.attribute(attr)
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(1)
                        .max(1)
                };
                let width = span("colspan");
                let height = span("rowspan").min(rows.len() - r);
                let end = c.checked_add(width).filter(|end| *end <= 128)?;
                let body = self.table_cell(cell, path, depth);
                for (offset, target) in grid[r..r + height].iter_mut().enumerate() {
                    target.resize_with(target.len().max(end), || None);
                    if target[c..end].iter().any(Option::is_some) {
                        return None;
                    }
                    let mut text = if offset == 0 {
                        body.clone()
                    } else {
                        String::new()
                    };
                    if width > 1 {
                        let _ = write!(text, " <!-- colspan:{width} -->");
                    }
                    if height > 1 {
                        text.push_str(if offset == 0 {
                            " <!-- vmerge:start -->"
                        } else {
                            " <!-- vmerge:continue -->"
                        });
                    }
                    target[c] = Some(text);
                    for covered in &mut target[c + 1..end] {
                        *covered = Some(String::new());
                    }
                }
                c = end;
            }
        }
        let cols = grid.iter().map(Vec::len).max().filter(|n| *n > 0)?;
        let mut output = String::from("\n\n");
        if !nested && let Some(id) = self.anchor(table, path) {
            let _ = write!(output, "\u{200b} {{#{id}}}\n\n");
        }
        if !nested && let Some(caption) = table.children().find(|n| named(*n, "caption")) {
            let text = self.render(caption, path, depth + 1);
            let _ = write!(output, "{}\n\n", text.trim());
        }
        for (r, row) in grid.into_iter().enumerate() {
            output.push('|');
            for c in 0..cols {
                let _ = write!(
                    output,
                    " {} |",
                    row.get(c).and_then(Option::as_deref).unwrap_or("")
                );
            }
            output.push('\n');
            if r == 0 {
                output.push('|');
                output.push_str(&" --- |".repeat(cols));
                output.push('\n');
            }
        }
        output.push('\n');
        Some(output)
    }

    fn children(&mut self, node: Node<'_, '_>, path: &str, depth: usize) -> String {
        node.children()
            .map(|child| self.render(child, path, depth + 1))
            .collect()
    }

    fn render(&mut self, node: Node<'_, '_>, path: &str, depth: usize) -> String {
        if depth > 96 {
            // Deeper than this, the text only (without recursion), so that nothing is lost.
            return format!("{} ", escaped(&plain(node)));
        }
        if node.is_text() {
            return escaped(node.text().unwrap_or(""));
        }
        if !node.is_element()
            || note(node)
            || node
                .attribute("id")
                .is_some_and(|id| self.notes.contains_key(&(path.into(), id.into())))
        {
            return String::new();
        }
        let tag = node.tag_name().name();
        match tag {
            "script" | "style" | "rt" | "rp" | "nav" => String::new(),
            "br" => "  \n".into(),
            "strong" | "b" | "em" | "i" | "sup" | "sub" | "u" | "s" | "del" | "mark" => {
                let content = self.children(node, path, depth);
                let marker = match tag {
                    "strong" | "b" => "**",
                    "sup" => "^",
                    "sub" => "~",
                    "u" => "++",
                    "s" | "del" => "~~",
                    "mark" => "==",
                    _ => "*",
                };
                if content.trim().is_empty() {
                    content
                } else {
                    format!("{marker}{}{marker}", content.trim())
                }
            }
            "ruby" => {
                // Each `rt` reads the base text since the one before it (HTML's ruby: `<ruby>漢<rt>かん</rt>字<rt>じ</rt></ruby>` is two); `rp`
                // (the parentheses for readers without ruby) is not text; base text after the last reading is plain.
                let usable = |t: &str| !t.trim().is_empty() && !t.contains(['{', '}', '|', '\\', '\n']);
                let mut out = String::new();
                let mut base = String::new();
                for child in node.children() {
                    if named(child, "rp") {
                        continue;
                    }
                    if named(child, "rt") {
                        let reading = plain(child);
                        if usable(&base) && usable(&reading) {
                            let _ = write!(out, "{{{}|{}}}", base.trim(), reading.trim());
                        } else {
                            out.push_str(&escaped(&base));
                        }
                        base.clear();
                    } else {
                        base.push_str(&plain(child));
                    }
                }
                out.push_str(&escaped(&base));
                out
            }
            "img" => {
                let alt = escaped(node.attribute("alt").unwrap_or(""));
                let Some((image, _)) = node
                    .attribute("src")
                    .and_then(|src| local_target(path, src))
                else {
                    return alt;
                };
                let uri = self.images.entry(image.clone()).or_insert_with(|| {
                    let ext = image.rsplit('.').next()?.to_ascii_lowercase();
                    let mime = match ext.as_str() {
                        "jpg" | "jpeg" => "jpeg",
                        "png" => "png",
                        "gif" => "gif",
                        "svg" => "svg+xml",
                        // WebP: a .docx does not hold it, so it goes in as PNG (#376 T05).
                        "webp" => "png",
                        _ => return None,
                    };
                    let data = self
                        .zip
                        .read_bounded(&image, MAX_XML.min(self.remaining))
                        .ok()??;
                    self.remaining -= data.len();
                    let data = if ext == "webp" { webp_as_png(&data)? } else { data };
                    let size = crate::markdown::infer_image_dimensions_px(&data, ibis_doc_model::MediaFormat::from_path(&image));
                    Some((format!(
                        "data:image/{mime};base64,{}",
                        STANDARD.encode(data)
                    ), size))
                });
                let Some((uri, natural)) = uri.clone() else {
                    return alt;
                };
                if natural.is_some_and(|(w, h)| u64::from(w) * u64::from(h) > MAX_PIXELS) {
                    return alt;
                }
                // Charge repeated references as well as unique image bytes.
                let Some(remaining) = self.remaining.checked_sub(uri.len()) else {
                    return alt;
                };
                self.remaining = remaining;
                let attributes = picture_size(node, natural).map_or(String::new(), |(w, h)| format!("{{width={w:.2}px height={h:.2}px}}"));
                format!("![{alt}]({uri}){attributes}")
            }
            "a" => {
                let label = self.children(node, path, depth);
                let Some(href) = node.attribute("href") else {
                    return label;
                };
                if let Some(target) = local_target(path, href) {
                    if let Some(index) = self.notes.get(&target) {
                        return format!("[^{index}]");
                    }
                    if let Some(id) = self.anchors.get(&target) {
                        return format!("[{}](#{id})", label.trim());
                    }
                }
                if href.starts_with("https://")
                    || href.starts_with("http://")
                    || href.starts_with("mailto:")
                {
                    const SAFE: percent_encoding::AsciiSet = NON_ALPHANUMERIC
                        .remove(b'/')
                        .remove(b':')
                        .remove(b'?')
                        .remove(b'&')
                        .remove(b'=')
                        .remove(b'%')
                        .remove(b'#')
                        .remove(b'.')
                        .remove(b'-')
                        .remove(b'_')
                        .remove(b'@');
                    return format!("[{}]({})", label.trim(), utf8_percent_encode(href, &SAFE));
                }
                label
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "figcaption" => {
                let content = self.children(node, path, depth);
                let target = self.anchor(node, path);
                let heading = tag
                    .as_bytes()
                    .get(1)
                    .filter(|_| tag.starts_with('h'))
                    .filter(|n| n.is_ascii_digit())
                    .map_or(String::new(), |n| {
                        format!("{} ", "#".repeat((n - b'0') as usize))
                    });
                let marker = target.map_or(String::new(), |id| format!(" {{#{id}}}"));
                let content = content.trim();
                if content.is_empty() {
                    target.map_or(String::new(), |id| format!("\n\n\u{200b} {{#{id}}}\n\n"))
                } else {
                    format!("\n\n{heading}{content}{marker}\n\n")
                }
            }
            "ul" | "ol" => {
                let mut list = String::from("\n\n");
                for (i, item) in node.children().filter(|n| named(*n, "li")).enumerate() {
                    if note(item)
                        || item
                            .attribute("id")
                            .is_some_and(|id| self.notes.contains_key(&(path.into(), id.into())))
                    {
                        continue;
                    }
                    let content = self.children(item, path, depth);
                    let marker = if tag == "ol" {
                        format!("{}. ", i + 1)
                    } else {
                        "- ".into()
                    };
                    for (line_index, line) in content.trim().lines().enumerate() {
                        let indent = if line_index == 0 {
                            marker.clone()
                        } else {
                            " ".repeat(marker.len())
                        };
                        let _ = writeln!(list, "{indent}{line}");
                    }
                }
                list.push('\n');
                list
            }
            "pre" => {
                let text = plain(node);
                let fence = "`".repeat(
                    text.split(|ch| ch != '`')
                        .map(str::len)
                        .max()
                        .unwrap_or(0)
                        .max(2)
                        + 1,
                );
                format!("\n\n{fence}\n{text}\n{fence}\n\n")
            }
            "table" => self
                .table(node, path, depth, false)
                .unwrap_or_else(|| self.children(node, path, depth)),
            "section" | "article" | "div" | "figure" | "blockquote" | "tr" | "td" | "th" => {
                let content = self.children(node, path, depth);
                self.anchor(node, path).map_or_else(
                    || format!("\n\n{}\n\n", content.trim()),
                    |id| format!("\n\n\u{200b} {{#{id}}}\n\n{}\n\n", content.trim()),
                )
            }
            _ => self.children(node, path, depth),
        }
    }
}

pub fn to_markdown(data: &[u8]) -> Result<String, Error> {
    Ok(read_book(data)?.markdown)
}

/// The package document's path: `META-INF/container.xml`'s first rootfile, or the package's one `.opf` when there is no container (#376, D9).
fn package_path(zip: &Archive<'_>, remaining: &mut usize) -> Result<String, Error> {
    if zip.contains("META-INF/container.xml") {
        let container = part(zip, "META-INF/container.xml", remaining)?;
        let container = xml(&container)?;
        return container
            .descendants()
            .find(|n| named(*n, "rootfile"))
            .and_then(|n| n.attribute("full-path"))
            .map(str::to_owned)
            .ok_or_else(|| Error::new("Missing EPUB rootfile"));
    }
    let mut packages: Vec<String> = zip.names().into_iter().filter(|n| n.to_ascii_lowercase().ends_with(".opf")).collect();
    packages.sort();
    match packages.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(Error::new("Missing EPUB rootfile")),
    }
}

/// Whether `META-INF/encryption.xml` encrypts a part of the text (`EncryptedData` whose `CipherReference` is one of `texts`). A font obfuscated
/// by the IDPF's or Adobe's algorithm is not: it is a font, and the text is read without it.
fn text_encrypted(zip: &Archive<'_>, texts: &[String], remaining: &mut usize) -> Result<bool, Error> {
    const FONT_OBFUSCATION: [&str; 2] = ["http://www.idpf.org/2008/embedding", "http://ns.adobe.com/pdf/enc#RC"];
    if !zip.contains("META-INF/encryption.xml") {
        return Ok(false);
    }
    let encryption = part(zip, "META-INF/encryption.xml", remaining)?;
    let encryption = xml(&encryption)?;
    Ok(encryption.descendants().filter(|n| named(*n, "EncryptedData")).any(|data| {
        let font = data
            .descendants()
            .find(|n| named(*n, "EncryptionMethod"))
            .and_then(|n| n.attribute("Algorithm"))
            .is_some_and(|algorithm| FONT_OBFUSCATION.contains(&algorithm));
        let target = data.descendants().find(|n| named(*n, "CipherReference")).and_then(|n| n.attribute("URI"));
        !font && target.is_some_and(|uri| local_target("", uri).is_some_and(|(path, _)| texts.contains(&path)))
    }))
}

fn read_book(data: &[u8]) -> Result<Book, Error> {
    let zip = Archive::new(data)?;
    if zip.read_bounded("mimetype", 20)?.as_deref().map(<[u8]>::trim_ascii) != Some(b"application/epub+zip") {
        return Err(Error::new("Not an EPUB package"));
    }
    let mut remaining = MAX_TOTAL;
    let opf_path = package_path(&zip, &mut remaining)?;
    let opf = opf_path.as_str();
    let opf_text = part(&zip, opf, &mut remaining)?;
    let package = xml(&opf_text)?;
    // EPUB 3, and EPUB 2 read the same way (its NCX is not used: the text's own headings are the outline; #376, D6).
    if !package
        .root_element()
        .attribute("version")
        .is_some_and(|v| v.starts_with("3.") || v.starts_with("2."))
    {
        return Err(Error::new("Only EPUB 2 and 3 are supported"));
    }
    if package.descendants().any(|n| {
        (named(n, "meta")
            && n.attribute("property") == Some("rendition:layout")
            && n.text().is_some_and(|s| s.trim() == "pre-paginated"))
            || (named(n, "itemref")
                && n.attribute("properties").is_some_and(|p| {
                    p.split_whitespace()
                        .any(|p| p == "rendition:layout-pre-paginated")
                }))
    }) {
        return Err(Error::new(format!("{FIXED_LAYOUT_ERROR} cannot be opened")));
    }
    let manifest: HashMap<_, _> = package
        .descendants()
        .filter(|n| named(*n, "item"))
        .filter_map(|n| Some((n.attribute("id")?, n)))
        .collect();
    let spine: Vec<_> = package
        .descendants()
        .filter(|n| named(*n, "itemref"))
        .collect();
    if spine.is_empty() || spine.len() > MAX_SPINE {
        return Err(Error::new("Invalid EPUB spine length"));
    }
    // The items of the reading order, then those outside it (`linear="no"`, such as notes a link opens) after them, so that a link to one still
    // has its place (#376, D3). The navigation document is not text (D4).
    let mut items: Vec<_> = spine.iter().filter(|item| item.attribute("linear") != Some("no")).collect();
    items.extend(spine.iter().filter(|item| item.attribute("linear") == Some("no")));
    let mut chapters = Vec::new();
    for item in items {
        let Some(entry) = item.attribute("idref").and_then(|id| manifest.get(id)) else {
            return Err(Error::new("EPUB spine refers to a missing manifest item"));
        };
        if entry.attribute("properties").is_some_and(|p| p.split_whitespace().any(|p| p == "nav")) {
            continue;
        }
        if entry.attribute("media-type") != Some("application/xhtml+xml") {
            if item.attribute("linear") == Some("no") {
                continue;
            }
            return Err(Error::new("EPUB spine item is not XHTML"));
        }
        let (path, _) = entry
            .attribute("href")
            .and_then(|href| local_target(opf, href))
            .ok_or_else(|| Error::new("Invalid EPUB spine path"))?;
        chapters.push(path);
    }
    if text_encrypted(&zip, &chapters, &mut remaining)? {
        return Err(Error::new(format!("{ENCRYPTED_ERROR} cannot be opened")));
    }
    let chapters: Vec<(String, String)> = chapters
        .into_iter()
        .map(|path| part(&zip, &path, &mut remaining).map(|text| (path, text)))
        .collect::<Result<_, _>>()?;
    let docs: Vec<_> = chapters
        .iter()
        .map(|(_, source)| xml(source))
        .collect::<Result<_, _>>()?;
    let mut renderer = Renderer {
        zip: &zip,
        anchors: HashMap::new(),
        notes: HashMap::new(),
        block_anchors: HashMap::new(),
        images: HashMap::new(),
        remaining,
    };
    let mut note_nodes = Vec::new();
    let mut legacy_notes = HashMap::new();
    for ((path, _), doc) in chapters.iter().zip(&docs) {
        for node in doc.descendants().filter(|n| named(*n, "a")) {
            let legacy_ref = node
                .attribute("class")
                .is_some_and(|classes| classes.split_whitespace().any(|c| c == "note-d"));
            if legacy_ref
                && let Some(id) = node.attribute("id")
                && let Some(target) = node
                    .attribute("href")
                    .and_then(|href| local_target(path, href))
            {
                legacy_notes.insert(target, (path.clone(), id.to_owned()));
            }
        }
    }
    for ((path, _), doc) in chapters.iter().zip(&docs) {
        let index = renderer.anchors.len() + 1;
        renderer
            .anchors
            .insert((path.clone(), String::new()), format!("epub{index}"));
        for node in doc.descendants().filter(Node::is_element) {
            if let Some(id) = node.attribute("id") {
                let key = (path.clone(), id.into());
                let legacy_note = named(node, "li")
                    && legacy_notes.get(&key).is_some_and(|backlink| {
                        node.children()
                            .find(Node::is_element)
                            .filter(|n| named(*n, "a"))
                            .and_then(|n| n.attribute("href"))
                            .and_then(|href| local_target(path, href))
                            .as_ref()
                            == Some(backlink)
                    });
                if note(node) || legacy_note {
                    note_nodes.push((path, node, legacy_note));
                    renderer.notes.insert(key, note_nodes.len());
                } else if !node.ancestors().any(note)
                    && let Some(block) = node
                        .ancestors()
                        // In a table: the outermost table (this tree's Markdown keeps no bookmark in a cell, so a link into a cell goes to its table).
                        .filter(|n| named(*n, "table"))
                        .last()
                        .or_else(|| {
                            node.ancestors().find(|n| {
                                n.is_element()
                                    && matches!(
                                        n.tag_name().name(),
                                        "h1" | "h2"
                                            | "h3"
                                            | "h4"
                                            | "h5"
                                            | "h6"
                                            | "p"
                                            | "figcaption"
                                            | "section"
                                            | "article"
                                            | "div"
                                            | "figure"
                                            | "blockquote"
                                            | "table"
                                    )
                            })
                        })
                {
                    let index = renderer.anchors.len() + 1;
                    let anchor = renderer
                        .block_anchors
                        .entry((path.clone(), block.id()))
                        .or_insert_with(|| format!("epub{index}"))
                        .clone();
                    renderer.anchors.insert(key, anchor);
                }
            }
        }
    }
    let mut output = String::from("---\n");
    for (tag, key) in [
        ("title", "title"),
        ("creator", "author"),
        ("language", "lang"),
    ] {
        if let Some(value) = package.descendants().find(|n| named(*n, tag)).map(plain) {
            let _ = writeln!(output, "{key}: {}", serde_json::Value::String(value));
        }
    }
    let modes = chapter_writing_modes(&zip, &chapters, &docs, &mut renderer.remaining);
    output.push_str("---\n\n");
    // The writing direction of each chapter with text: its own, or the one before it (the first: vertical when the spine goes from right to left).
    let mut vertical = modes
        .iter()
        .flatten()
        .next()
        .copied()
        .unwrap_or_else(|| package.descendants().find(|n| named(*n, "spine")).and_then(|n| n.attribute("page-progression-direction")) == Some("rtl"));
    let mut directions = Directions::new();
    for (((path, _), doc), mode) in chapters.iter().zip(&docs).zip(modes) {
        if let Some(body) = doc.descendants().find(|n| named(*n, "body")) {
            let content = renderer.children(body, path, 0);
            if !content.trim().is_empty() {
                vertical = mode.unwrap_or(vertical);
                let anchor = &renderer.anchors[&(path.clone(), String::new())];
                directions.push((anchor.clone(), vertical));
                let _ = write!(output, "\u{200b} {{#{anchor}}}\n\n{}\n\n", content.trim());
            }
        }
    }
    for (index, (path, node, legacy)) in note_nodes.into_iter().enumerate() {
        let backlink = legacy
            .then(|| node.children().find(Node::is_element))
            .flatten();
        let text: String = node
            .children()
            .filter(|child| Some(*child) != backlink)
            .map(|child| renderer.render(child, path, 1))
            .collect();
        let _ = writeln!(output, "[^{}]:", index + 1);
        for line in text.trim().lines() {
            let _ = writeln!(output, "    {line}");
        }
        output.push('\n');
    }
    Ok(Book { markdown: output, directions })
}
