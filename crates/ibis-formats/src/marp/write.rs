// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A Marp deck saved as Markdown (GitHub #404, U1): the file it was read from, with the slides that are still what they were made as written as
//! their own lines, byte for byte, the changed ones written anew, and the front matter's `theme:` set to the theme now chosen.

use ibis_doc_model::marp::{MarpHandoutBlock, MarpOrigin, MarpRole};
use ibis_doc_model::text::{Paragraph, TextBody, TextField};
use ibis_doc_model::{Presentation, ShapeId, ShapeKind, Slide, SlideLink};

use super::themes;

/// The separator written between slides that had none of their own (a slide moved, a slide added).
const SEPARATOR: &str = "\n---\n";

/// `presentation` as a Marp deck's Markdown.
pub fn write(presentation: &Presentation) -> String {
    let Some(origin) = presentation.marp.as_deref() else {
        return fresh(presentation);
    };
    let mut out = String::new();
    // The front matter, its `theme:` the one the colours now are.
    let theme = themes::theme_of_colors(&presentation.theme_colors).map(|t| t.name);
    let front = origin.front_matter.clone().map(|r| origin.text[r].to_string()).unwrap_or_default();
    match theme.filter(|t| *t != origin.theme) {
        Some(theme) => out.push_str(&with_theme(&front, &theme)),
        None => out.push_str(&front),
    }
    // The slides as they were made, in the colours of the theme now chosen: a theme changed is not an edit of a slide (its lines stay).
    let mut made = presentation.clone();
    made.slides = origin.slides.iter().map(|o| o.built.clone()).collect();
    made.resolve_theme_colors();
    let count = presentation.slides.len();
    for (n, slide) in presentation.slides.iter().enumerate() {
        let last = n + 1 == count;
        let own = origin.slides.iter().find(|s| s.id == slide.id);
        match own {
            Some(own) if made.slides.iter().any(|m| m.id == slide.id && m == slide) => out.push_str(&origin.text[own.range.clone()]),
            _ => out.push_str(&slide_markdown(slide, origin, own.map(|o| (o.range.clone(), o.roles.as_slice(), o.handouts.as_slice(), o.diagrams.as_slice())))),
        }
        if last {
            continue;
        }
        // The separator after the slide as it was, when it had one and is not now the last.
        match own.map(|o| o.separator.clone()).filter(|r| !r.is_empty()) {
            Some(range) => out.push_str(&origin.text[range]),
            None if own.is_some_and(|o| o.separator.is_empty() && o.range.end < origin.text.len()) => {}
            None => out.push_str(SEPARATOR),
        }
    }
    out
}

/// The front matter `front` with `theme:` set to `theme` (the line replaced, or put before the closing `---`; a file with none gets one).
fn with_theme(front: &str, theme: &str) -> String {
    if front.is_empty() {
        return format!("---\nmarp: true\ntheme: {theme}\n---\n");
    }
    let newline = if front.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = front.split_inclusive('\n').map(str::to_string).collect();
    if let Some(line) = lines.iter_mut().skip(1).find(|l| super::parse::key_value(l.trim_end()).is_some_and(|(k, _)| k == "theme") && !l.starts_with([' ', '\t'])) {
        let end = if line.ends_with("\r\n") { "\r\n" } else if line.ends_with('\n') { "\n" } else { "" };
        *line = format!("theme: {theme}{end}");
    } else {
        let close = lines.len().saturating_sub(1);
        lines.insert(close, format!("theme: {theme}{newline}"));
    }
    lines.concat()
}

/// A deck with no file of its own: `marp: true` and its slides.
fn fresh(presentation: &Presentation) -> String {
    let mut out = String::from("---\nmarp: true\n");
    if let Some(theme) = themes::theme_of_colors(&presentation.theme_colors) {
        out.push_str(&format!("theme: {}\n", theme.name));
    }
    out.push_str("---\n");
    let empty = MarpOrigin { text: String::new(), front_matter: None, slides: Vec::new(), theme: String::new(), fitted: false };
    let slides: Vec<String> = presentation.slides.iter().map(|s| slide_markdown(s, &empty, None)).collect();
    out.push_str(&slides.join(SEPARATOR));
    out
}

/// Image lines outside `:::handout` containers and fenced code blocks.
fn slide_picture_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut code_fence: Option<(char, usize)> = None;
    let mut handout: Option<(usize, Option<(char, usize)>)> = None;
    for raw_line in text.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        if let Some((open_colons, inner)) = &mut handout {
            if let Some((c, n)) = *inner {
                if super::parse::fence_close(line, c, n) {
                    *inner = None;
                }
            } else if let Some(f) = super::parse::fence_open(line) {
                *inner = Some(f);
            } else if super::parse::handout_fence_close(line, *open_colons) {
                handout = None;
            }
            continue;
        }
        if let Some((c, n)) = code_fence {
            if super::parse::fence_close(line, c, n) {
                code_fence = None;
            }
            continue;
        }
        if let Some(open_colons) = super::parse::handout_fence_open(line) {
            handout = Some((open_colons, None));
            continue;
        }
        if let Some(f) = super::parse::fence_open(line) {
            code_fence = Some(f);
            continue;
        }
        if line.trim_start().starts_with("![") {
            out.push(line.to_string());
        }
    }
    out
}

/// Extract `(title, body_markdown)` from a slide for handout generation (#404 stage 2-D).
/// Works identically for Marp decks (using `roles`) and plain `.pptx` presentations (`roles = None`).
pub(crate) fn slide_summary_markdown(slide: &Slide, roles: Option<&[(ShapeId, MarpRole)]>) -> (Option<String>, String) {
    let role_of = |id: ShapeId| roles.and_then(|rs| rs.iter().find(|(s, _)| *s == id).map(|(_, r)| *r));
    let mut title: Option<String> = None;
    let mut body_md = String::new();
    for shape in &slide.shapes {
        let r = role_of(shape.id);
        match (&shape.kind, r) {
            (_, Some(MarpRole::Header | MarpRole::Footer | MarpRole::Number | MarpRole::Background | MarpRole::Picture | MarpRole::Missing | MarpRole::Logo | MarpRole::Decoration)) => {}
            (kind, Some(MarpRole::Title)) if text_of(kind).is_some() => {
                let body = text_of(kind).expect("a text");
                let text = plain_text(body);
                if !text.is_empty() && title.is_none() {
                    title = Some(text);
                }
            }
            (ShapeKind::Table(table), _) => {
                append_table_markdown(table, &mut body_md);
            }
            (kind, _) => {
                if let Some(body) = text_of(kind) {
                    // For plain `.pptx` (no Marp roles), detect title by shape name or first short heading shape.
                    let is_named_title = roles.is_none()
                        && title.is_none()
                        && slide
                            .shape_names
                            .get(&shape.id)
                            .is_some_and(|n| n.to_ascii_lowercase().contains("title") && !n.to_ascii_lowercase().contains("subtitle"));
                    if is_named_title {
                        let text = plain_text(body);
                        if !text.is_empty() {
                            title = Some(text);
                            continue;
                        }
                    }
                    let text = body_markdown(body);
                    if !text.trim().is_empty() {
                        if roles.is_none() && title.is_none() && body.paragraphs.len() == 1 && body.paragraphs[0].bullet.is_none() {
                            let plain = plain_text(body);
                            if !plain.is_empty() && plain.chars().count() <= 120 {
                                title = Some(plain);
                                continue;
                            }
                        }
                        body_md.push_str(&text);
                        if !body_md.ends_with("\n\n") {
                            body_md.push('\n');
                        }
                    }
                }
            }
        }
    }
    (title, body_md)
}

fn plain_text(body: &TextBody) -> String {
    body.paragraphs
        .iter()
        .map(|p| {
            p.runs
                .iter()
                .filter(|r| r.style.field != Some(TextField::SlideNumber))
                .map(|r| r.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn append_table_markdown(table: &ibis_doc_model::Table, out: &mut String) {
    for (r, row) in table.rows.iter().enumerate() {
        let cells: Vec<String> = row.cells.iter().map(|c| c.text.paragraphs.iter().map(|p| runs_markdown_with(p, r > 0)).collect::<Vec<_>>().join(" ").replace('|', "\\|")).collect();
        out.push_str(&format!("| {} |\n", cells.join(" | ")));
        if r == 0 {
            let marks: Vec<&str> = row
                .cells
                .iter()
                .map(|c| match c.text.paragraphs.first().and_then(|p| p.align) {
                    Some(ibis_doc_model::text::TextAlign::Center) => ":---:",
                    Some(ibis_doc_model::text::TextAlign::Right) => "---:",
                    _ => "---",
                })
                .collect();
            out.push_str(&format!("|{}|\n", marks.join("|")));
        }
    }
    out.push('\n');
}

/// A slide written anew: its directives as they were in the file, its title, its text, tables, diagrams, pictures, notes, and `:::handout` blocks.
fn slide_markdown(
    slide: &Slide,
    origin: &MarpOrigin,
    own: Option<(std::ops::Range<usize>, &[(ShapeId, MarpRole)], &[MarpHandoutBlock], &[(ShapeId, String, String)])>,
) -> String {
    let mut out = String::from("\n");
    let role = |id| own.as_ref().and_then(|(_, roles, _, _)| roles.iter().find(|(s, _)| *s == id).map(|(_, r)| *r));
    let diagram_src = |id| own.as_ref().and_then(|(_, _, _, diags)| diags.iter().find(|(s, _, _)| *s == id).map(|(_, lang, src)| (lang.as_str(), src.as_str())));
    // The lines of the old text kept as they were: its directives, its pictures (the slide does not know a picture's file), and its `:::handout` blocks.
    let mut pictures = Vec::new();
    let mut handouts: Vec<String> = Vec::new();
    let mut level = 1;
    if let Some((range, _, origin_handouts, _)) = &own {
        let text = &origin.text[range.clone()];
        let read = super::parse::read_slide(text);
        for (key, value) in &read.directives {
            out.push_str(&format!("<!-- {key}: {value} -->\n"));
        }
        if !read.directives.is_empty() {
            out.push('\n');
        }
        if let Some(super::parse::Block::Heading { level: l, .. }) = read.blocks.first() {
            level = usize::from(*l);
        }
        pictures = slide_picture_lines(text);
        if !origin_handouts.is_empty() {
            handouts = origin_handouts.iter().map(|h| h.raw.clone()).collect();
        } else {
            handouts = read.handouts.into_iter().map(|h| h.raw).collect();
        }
    }
    for shape in &slide.shapes {
        let r = role(shape.id);
        match (&shape.kind, r) {
            (_, Some(MarpRole::Header | MarpRole::Footer | MarpRole::Number | MarpRole::Background | MarpRole::Picture | MarpRole::Missing | MarpRole::Logo | MarpRole::Decoration)) => {}
            (kind, Some(MarpRole::Diagram)) => {
                let recovered = diagram_src(shape.id).or_else(|| match kind {
                    ShapeKind::Picture(p) => p
                        .alt_text
                        .title
                        .strip_prefix("__diagram__:")
                        .map(|lang| (lang, p.alt_text.description.as_str())),
                    _ => None,
                });
                if let Some((lang, src)) = recovered {
                    if lang == "table" {
                        // A chart of a Markdown table (`_chart:`, #394): the table's own lines.
                        out.push_str(&format!("{src}\n\n"));
                    } else {
                        let fence = if src.contains("```") { "````" } else { "```" };
                        out.push_str(&format!("{fence}{lang}\n{src}\n{fence}\n\n"));
                    }
                }
            }
            (kind, Some(MarpRole::Title)) if text_of(kind).is_some() => {
                let body = text_of(kind).expect("a text");
                // (A title is bold by its own format: not written as `**`.)
                let title: Vec<String> = body.paragraphs.iter().map(|p| runs_markdown_with(p, false)).collect();
                out.push_str(&format!("{} {}\n\n", "#".repeat(level), title.join(" ")));
            }
            (ShapeKind::Table(table), _) => {
                append_table_markdown(table, &mut out);
            }
            (kind, _) => {
                if let Some(body) = text_of(kind) {
                    let text = body_markdown(body);
                    if !text.trim().is_empty() {
                        out.push_str(&text);
                        out.push('\n');
                    }
                }
            }
        }
    }
    for line in pictures {
        out.push_str(&line);
        out.push_str("\n\n");
    }
    for note in slide.notes.split("\n\n").filter(|n| !n.trim().is_empty()) {
        out.push_str(&format!("<!-- {} -->\n\n", note.trim().replace("-->", "- ->")));
    }
    for raw_handout in handouts {
        if !raw_handout.trim().is_empty() {
            out.push_str(raw_handout.trim_end());
            out.push_str("\n\n");
        }
    }
    out
}

fn text_of(kind: &ShapeKind) -> Option<&TextBody> {
    match kind {
        ShapeKind::TextBox(body) => Some(body),
        ShapeKind::Auto(auto) => auto.text.as_ref(),
        _ => None,
    }
}

/// A body's paragraphs as Markdown: bullets as list items (two spaces a level), numbered ones as `1.`, others as paragraphs.
fn body_markdown(body: &TextBody) -> String {
    let mut out = String::new();
    let mut in_list = false;
    let mut in_code = false;
    for paragraph in &body.paragraphs {
        // A paragraph all in the code face is a line of a code block.
        let code = !paragraph.runs.is_empty() && paragraph.bullet.is_none() && paragraph.runs.iter().all(|r| crate::markdown::is_code_font(r.style.font.as_deref()));
        if code != in_code {
            if in_list {
                out.push('\n');
                in_list = false;
            }
            out.push_str(if code { "```\n" } else { "```\n\n" });
            in_code = code;
        }
        if code {
            out.push_str(&paragraph.runs.iter().map(|r| r.text.as_str()).collect::<String>());
            out.push('\n');
            continue;
        }
        let text = runs_markdown(paragraph);
        match &paragraph.bullet {
            Some(bullet) => {
                let indent = "  ".repeat(usize::from(paragraph.level));
                let marker = if bullet.auto.is_some() { bullet.text.clone() } else { "-".to_string() };
                out.push_str(&format!("{indent}{marker} {text}\n"));
                in_list = true;
            }
            None => {
                if in_list {
                    out.push('\n');
                    in_list = false;
                }
                if paragraph.line_break && out.ends_with("\n\n") {
                    out.pop();
                    out.pop();
                    out.push_str("<br>");
                }
                out.push_str(&text);
                out.push_str("\n\n");
            }
        }
    }
    if in_code {
        out.push_str("```\n\n");
    }
    if in_list {
        out.push('\n');
    }
    out
}

/// A paragraph's runs as Markdown (bold, italic, code, links); a page number is its number.
fn runs_markdown(paragraph: &Paragraph) -> String {
    runs_markdown_with(paragraph, true)
}

/// `runs_markdown`, bold written as `**` only when `bold` (a title's and a table header's bold is their own format's).
fn runs_markdown_with(paragraph: &Paragraph, bold: bool) -> String {
    let mut out = String::new();
    for run in &paragraph.runs {
        if run.style.field == Some(TextField::SlideNumber) {
            continue;
        }
        // An equation (#394): `$…$` in the line, `$$ … $$` a display one.
        if let Some(math) = &run.style.math {
            let tex = math.to_latex();
            out.push_str(&if run.style.math_inline { format!("${tex}$") } else { format!("$$\n{tex}\n$$") });
            continue;
        }
        let mut text = run.text.clone();
        if crate::markdown::is_code_font(run.style.font.as_deref()) {
            text = format!("`{text}`");
        } else {
            if run.style.italic == Some(true) {
                text = format!("*{text}*");
            }
            if bold && run.style.bold == Some(true) {
                text = format!("**{text}**");
            }
        }
        if let Some(SlideLink::Url(url)) = &run.style.link {
            text = format!("[{text}]({url})");
        }
        out.push_str(&text);
    }
    out
}
