// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A Marp deck saved as Markdown (GitHub #404, U1): the file it was read from, with the slides that are still what they were made as written as
//! their own lines, byte for byte, the changed ones written anew, and the front matter's `theme:` set to the theme now chosen.

use ibis_doc_model::marp::{MarpOrigin, MarpRole};
use ibis_doc_model::text::{Paragraph, TextBody, TextField};
use ibis_doc_model::{Presentation, ShapeKind, Slide, SlideLink};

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
            _ => out.push_str(&slide_markdown(slide, origin, own.map(|o| (o.range.clone(), o.roles.as_slice())))),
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

/// A slide written anew: its directives as they were in the file, its title, its text and tables, its pictures as the file named them, its notes.
fn slide_markdown(slide: &Slide, origin: &MarpOrigin, own: Option<(std::ops::Range<usize>, &[(ibis_doc_model::ShapeId, MarpRole)])>) -> String {
    let mut out = String::from("\n");
    let role = |id| own.as_ref().and_then(|(_, roles)| roles.iter().find(|(s, _)| *s == id).map(|(_, r)| *r));
    // The lines of the old text kept as they were: its directives and its pictures (the slide does not know a picture's file).
    let mut pictures = Vec::new();
    let mut level = 1;
    if let Some((range, _)) = &own {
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
        pictures = text.lines().filter(|l| l.trim_start().starts_with("![")).map(str::to_string).collect();
    }
    for shape in &slide.shapes {
        let r = role(shape.id);
        match (&shape.kind, r) {
            (_, Some(MarpRole::Header | MarpRole::Footer | MarpRole::Number | MarpRole::Background | MarpRole::Picture | MarpRole::Missing)) => {}
            (kind, Some(MarpRole::Title)) if text_of(kind).is_some() => {
                let body = text_of(kind).expect("a text");
                // (A title is bold by its own format: not written as `**`.)
                let title: Vec<String> = body.paragraphs.iter().map(|p| runs_markdown_with(p, false)).collect();
                out.push_str(&format!("{} {}\n\n", "#".repeat(level), title.join(" ")));
            }
            (ShapeKind::Table(table), _) => {
                for (r, row) in table.rows.iter().enumerate() {
                    // (The header's cells are bold by the table's own format.)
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
