// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The CommonMark guard (#286). The reader keeps a document's formatting in paragraph and run properties, which cannot carry every
//! CommonMark construct exactly (a list inside a quote inside a list, an HTML block, a reference link...). Before the reader runs, this
//! module cuts the text into its top-level blocks with a CommonMark parser (pulldown-cmark), asks the reader to read and write each
//! block alone, and compares the HTML of what went in with the HTML of what comes out. A block that does not come out the same is
//! kept as it was written, as an editable source paragraph (the style `Markdown Source`, written back verbatim), so that opening and
//! saving a Markdown document never changes what it says. A block that uses what the CommonMark specification does not have (tables,
//! footnotes, task lists, the dialect's directives, attributes, math, diagrams and charts) is not tested: the reader owns it.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, html};

/// The marker a source block leaves in the text for the reader (a paragraph of only this text becomes the source paragraph).
pub(super) const MARKER_PREFIX: &str = "\u{f8ff}ibis-markdown-source-";

/// What the guard made of a body: the text to read, and the blocks kept as they were written (the marker in the text names an index).
pub(super) struct Guarded {
    pub text: String,
    pub sources: Vec<String>,
}

pub(super) fn marker(index: usize) -> String {
    format!("{MARKER_PREFIX}{index}\u{f8ff}")
}

/// The index a paragraph's text names, if it is a marker.
pub(super) fn marker_index(text: &str) -> Option<usize> {
    text.strip_prefix(MARKER_PREFIX)?.strip_suffix('\u{f8ff}')?.parse().ok()
}

fn extended_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
        | Options::ENABLE_DEFINITION_LIST
}

/// The HTML of a text as a reader sees it: whitespace does not matter outside `<pre>` (a soft line break is a space), and between tags.
pub(super) fn normalised_html(text: &str) -> String {
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(text, Options::empty()));
    let mut normalised = String::new();
    let mut rest = out.as_str();
    while !rest.is_empty() {
        let (flow, pre, after) = match rest.find("<pre") {
            Some(start) => match rest[start..].find("</pre>") {
                Some(end) => (&rest[..start], &rest[start..start + end + 6], &rest[start + end + 6..]),
                None => (&rest[..start], &rest[start..], ""),
            },
            None => (rest, "", ""),
        };
        let mut previous_space = false;
        for c in flow.chars() {
            if c.is_whitespace() {
                if !previous_space {
                    normalised.push(' ');
                }
                previous_space = true;
            } else {
                normalised.push(c);
                previous_space = false;
            }
        }
        normalised.push_str(pre);
        rest = after;
    }
    // A space next to a tag is not told from none.
    normalised.replace("> ", ">").replace(" <", "<")
}

/// Whether a block (seen through the extended parser, as `events`) or its text uses what is the dialect's own.
fn is_dialect(events: &[Event<'_>], unit: &str, images_load: bool) -> bool {
    // Ordinary code blocks (fenced with non-dialect info string, or indented) are pure CommonMark:
    // never scan their info string or body for inline math (`$...$`), `:::`, `<kbd>`, etc.
    // (Fixes CommonMark 0.31.2 Example 143 `~~~~ ruby startline=3 $%@#$` and keeps code fences untouched.)
    if let Some(Event::Start(Tag::CodeBlock(kind))) = events.first() {
        return match kind {
            CodeBlockKind::Fenced(info) => {
                let lang = info.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                matches!(lang.as_str(), "math" | "latex" | "tex" | "chart" | "mermaid" | "plantuml" | "puml" | "bibtex")
            }
            CodeBlockKind::Indented => false,
        };
    }
    for event in events {
        match event {
            Event::Start(Tag::Table(_) | Tag::FootnoteDefinition(_) | Tag::Strikethrough | Tag::DefinitionList | Tag::MetadataBlock(_))
            | Event::TaskListMarker(_)
            | Event::FootnoteReference(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => return true,
            Event::Start(Tag::BlockQuote(Some(_))) => return true,
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let lang = info.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                if matches!(lang.as_str(), "math" | "latex" | "tex" | "chart" | "mermaid" | "plantuml" | "puml" | "bibtex") {
                    return true;
                }
            }
            _ => {}
        }
    }
    const MARKERS: &[&str] = &[
        "::: ", "[!NOTE]", "[!TIP]", "[!IMPORTANT]", "[!WARNING]", "[!CAUTION]", "<kbd>", "<KBD>", "{#", "{.", "{width", "{height", "{++", "{--", "{>>", "{~~", "$$", "[[toc]]", "\\newpage", "\\pagebreak", "\\columnbreak",
        "《", "｜", "<!-- pagebreak", "<!-- columnbreak", "<!-- fixed-layout", "[TOC]", "[^", "](data:", "{漢字", "{{form:", "<!-- docx-", "<!-- /docx-", "docx-spacing=", "<!-- vmerge", "<!-- hmerge", "<!-- colspan", "<!-- rowspan",
    ];
    if MARKERS.iter().any(|m| unit.contains(m)) || has_span(unit, "==") || has_span(unit, "++") || has_inline_math(unit) {
        return true;
    }
    images_load && unit.contains("![")
}

/// Whether `text` holds inline math as the reader reads it (#397): `$ \alpha $` is a formula here, though CommonMark's math (pulldown-cmark) does not take a `$` followed by a space.
fn has_inline_math(text: &str) -> bool {
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '$' if super::inline_math_end(&text[at + 1..]).is_some() => return true,
            _ => {}
        }
    }
    false
}

/// Whether `text` holds `==highlighted==` or `++underlined++` text: the mark, a character that is not a space or the mark, and the mark again.
fn has_span(text: &str, mark: &str) -> bool {
    let mut rest = text;
    while let Some(at) = rest.find(mark) {
        let after = &rest[at + mark.len()..];
        if after.chars().next().is_some_and(|c| !c.is_whitespace() && !mark.contains(c)) {
            if let Some(end) = after.find(mark) {
                if after[..end].chars().next_back().is_some_and(|c| !c.is_whitespace() && !mark.contains(c)) {
                    return true;
                }
            }
        }
        rest = &rest[at + mark.len()..];
        // Skip a run of the mark's character (an underline of a heading: `=====`).
        rest = rest.trim_start_matches(|c: char| mark.contains(c));
    }
    false
}

/// Cut `body` into its top-level blocks and keep, as source, each that `round_trips` says would not come out as it went in.
/// `round_trips(unit, definitions)` reads and writes the unit alone (the definitions of the reference links of the whole text are
/// there for the links to refer to) and tells whether the HTML is the same.
pub(super) fn guard(body: &str, images_load: bool, round_trips: &mut dyn FnMut(&str, &str) -> bool) -> Guarded {
    // Each top-level block, as a line-aligned range of the text.
    let mut units: Vec<(usize, usize, bool, u8)> = Vec::new(); // start, end, dialect, kind (1 bullet list, 5 ordered list, 2 indented code, 3 HTML block)
    {
        let mut depth = 0usize;
        let mut start = None::<usize>;
        let mut events: Vec<Event<'_>> = Vec::new();
        for (event, range) in Parser::new_ext(body, extended_options()).into_offset_iter() {
            match &event {
                Event::Start(_) => {
                    if depth == 0 {
                        start = Some(range.start);
                        events.clear();
                    }
                    depth += 1;
                    events.push(event.clone());
                }
                Event::End(_) => {
                    depth = depth.saturating_sub(1);
                    events.push(event.clone());
                    if depth == 0 {
                        let from = start.take().unwrap_or(range.start);
                        let line_start = body[..from].rfind('\n').map_or(0, |n| n + 1);
                        let unit = &body[line_start..range.end.min(body.len())];
                        let kind = match events.first() {
                            Some(Event::Start(Tag::List(None))) => 1,
                            Some(Event::Start(Tag::List(Some(_)))) => 5,
                            Some(Event::Start(Tag::CodeBlock(CodeBlockKind::Indented))) => 2,
                            Some(Event::Start(Tag::HtmlBlock)) => 3,
                            _ => 0,
                        };
                        units.push((line_start, range.end.min(body.len()), is_dialect(&events, unit, images_load), kind));
                    }
                }
                _ => {
                    if depth == 0 {
                        // A leaf at the top level (a rule, an HTML line).
                        let line_start = body[..range.start].rfind('\n').map_or(0, |n| n + 1);
                        let unit = &body[line_start..range.end.min(body.len())];
                        units.push((line_start, range.end.min(body.len()), is_dialect(std::slice::from_ref(&event), unit, images_load), 0));
                    } else {
                        events.push(event.clone());
                    }
                }
            }
        }
    }
    units.sort_by_key(|u| u.0);
    // What lies between the blocks and is not blank: the definitions of reference links. They stay as source, and the units refer to them.
    let mut pieces: Vec<(usize, usize, bool, bool, u8)> = Vec::new(); // start, end, dialect, is a gap, kind
    let mut at = 0usize;
    for &(from, to, dialect, kind) in &units {
        if from > at && !body[at..from].trim().is_empty() {
            pieces.push((at, from, false, true, 0));
        }
        pieces.push((from, to, dialect, false, kind));
        at = at.max(to);
    }
    if at < body.len() && !body[at..].trim().is_empty() {
        pieces.push((at, body.len(), false, true, 0));
    }
    let definitions: String = pieces
        .iter()
        .filter(|p| p.3)
        .map(|p| format!("{}\n", body[p.0..p.1].trim_matches('\n')))
        .collect();
    // Which blocks are kept as source: the gaps, those that do not round trip, and what the reader would join with a block before it.
    let mut keep: Vec<bool> = Vec::with_capacity(pieces.len());
    {
        let mut previous_kind = 0u8;
        for &(from, to, dialect, gap, kind) in &pieces {
            let unit = &body[from..to];
            // A list that follows a list of another marker is a list of its own: the reader would join them.
            let k = if !gap && !dialect && kind == 3 && super::hidden::is_hidden_block(unit) {
                // A comment or a style element is not drawn: kept as written, as a hidden paragraph (K0188).
                true
            } else if gap || (matches!(kind, 1 | 5) && matches!(previous_kind, 1 | 5) && (kind == previous_kind || unit.starts_with("  "))) {
                true
            } else if dialect {
                false
            } else {
                !round_trips(unit.trim_end_matches('\n'), &definitions)
            };
            if k && std::env::var_os("IBIS_MD_GUARD_TRACE").is_some() && (gap || (matches!(kind, 1 | 5) && matches!(previous_kind, 1 | 5) && (kind == previous_kind || unit.starts_with("  ")))) {
                eprintln!("markdown guard: reason {} {:?}", if gap { "gap" } else { "list after list" }, unit.chars().take(40).collect::<String>());
            }
            keep.push(k);
            previous_kind = kind;
        }
        // A raw HTML block whose `<pre>` (or script, style, textarea) is closed in a later block: the blocks between stay as written.
        let mut open: Option<&str> = None;
        for (index, &(from, to, _, gap, kind)) in pieces.iter().enumerate() {
            let unit = body[from..to].to_ascii_lowercase();
            if gap {
                continue;
            }
            if let Some(tag) = open {
                keep[index] = true;
                if unit.contains(&format!("</{tag}")) {
                    open = None;
                }
                continue;
            }
            for tag in ["pre", "script", "style", "textarea"] {
                // (Only a raw HTML block opens one: a word of the text, or a code span, that says `<pre>` opens nothing.)
                if kind == 3 && unit.matches(&format!("<{tag}")).count() > unit.matches(&format!("</{tag}")).count() {
                    keep[index] = true;
                    open = Some(tag);
                    break;
                }
            }
        }
        // A code block that follows a list is read as more of the list's last item when it is indented enough: both stay as they were.
        for index in 1..pieces.len() {
            if pieces[index].4 == 2 && matches!(pieces[index - 1].4, 1 | 5) {
                keep[index] = true;
                keep[index - 1] = true;
            }
        }
    }
    let mut text = String::new();
    let mut sources = Vec::new();
    let mut cursor = 0usize;
    for (index, (from, to, _dialect, _gap, _kind)) in pieces.iter().copied().enumerate() {
        // The text before the piece that is no piece (blank lines) is kept; two blocks that touched are parted by a blank line
        // (the reader would take them for one paragraph).
        let between = &body[cursor..from.max(cursor)];
        text.push_str(between);
        if !text.is_empty() && !between.lines().any(|l| l.trim().is_empty()) && !text.ends_with("\n\n") {
            text.push_str(if text.ends_with('\n') { "\n" } else { "\n\n" });
        }
        cursor = to;
        let unit = &body[from..to];
        let keep_as_source = keep[index];
        if keep_as_source {
            sources.push(unit.trim_matches('\n').to_string());
            text.push_str("\n\n");
            text.push_str(&marker(sources.len() - 1));
            text.push_str("\n\n");
        } else {
            text.push_str(unit);
        }
    }
    if std::env::var_os("IBIS_MD_GUARD_TRACE").is_some() {
        eprintln!("markdown guard: {} blocks kept of {} units", sources.len(), keep.len());
    }
    text.push_str(&body[cursor.min(body.len())..]);
    Guarded { text, sources }
}
