// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The ids of the headings of a Markdown document (K0188), so that `[text](#1-p1-概要)` goes to its heading.
//!
//! CommonMark has no ids of headings. The rule is GitHub's (github-slugger, the code behind GitHub's rendering of `.md` files, MIT): lower the text, remove
//! what is neither a letter, a mark, a number, `_`, `-` nor a space, and make each space a `-`; a second heading with the same id gets `-1`, a third `-2`
//! (an id already taken, by an explicit `{#id}` too, is never given twice). GitHub-like on purpose (the user's decision, K0188 U1, U2): a full-width letter is lowered
//! and kept, an emoji, a full-width mark and a full-width space are removed, a run of spaces is a run of `-`, and the id is compared as written (`#1-P1-概要` does not go).
//! The one place the rule is written: the reader gives the ids, the writer asks [`is_automatic`] not to write them back as `{#id}`.

use ibis_doc_model::{Block, FlowParagraph};
use std::collections::HashSet;

/// The id github-slugger makes of the text of a heading (before the number of a repeat). A mark stays with the letter it follows (the cluster part,
/// `ibis_doc_model::cluster`, not a list of ours), and a mark that follows nothing that is kept (an emoji's selector) goes with it.
pub(super) fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut after_kept = false;
    for c in text.to_lowercase().chars() {
        if c == ' ' {
            out.push('-');
            after_kept = false;
        } else if c == '-' {
            out.push(c);
            after_kept = false;
        } else if c.is_alphanumeric() || c == '_' {
            out.push(c);
            after_kept = true;
        } else if after_kept && ibis_doc_model::cluster::is_cluster_extender(c) {
            out.push(c);
        } else {
            after_kept = false;
        }
    }
    out
}

/// Whether `id` is what [`slug`] (or the repeat of it: `-1`, `-2`...) makes of `text`: an id that is the heading's own and is not written as `{#id}`.
pub(super) fn is_automatic(id: &str, text: &str) -> bool {
    let base = slug(text);
    match id.strip_prefix(base.as_str()) {
        Some("") => true,
        Some(rest) => rest.strip_prefix('-').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
        None => false,
    }
}

/// Whether the paragraph is a heading, by the name of its style (`Heading 1`...).
pub(super) fn is_heading(p: &FlowParagraph) -> bool {
    p.style.as_deref().is_some_and(|s| s.strip_prefix("Heading").or_else(|| s.strip_prefix("heading ")).is_some_and(|n| n.trim().parse::<u8>().is_ok()))
}

/// What of a paragraph is drawn: its text without the hidden runs (a comment in a heading is not a part of its id, as in GitHub's HTML).
pub(super) fn visible_text(p: &FlowParagraph) -> String {
    let mut out = String::new();
    for run in &p.runs {
        if run.format.hidden == Some(true) {
            continue;
        }
        match &run.kind {
            ibis_doc_model::FlowRunKind::Text(t) => out.push_str(t),
            ibis_doc_model::FlowRunKind::Field { shown, .. } | ibis_doc_model::FlowRunKind::PageRef { shown, .. } => out.push_str(shown),
            ibis_doc_model::FlowRunKind::LineBreak | ibis_doc_model::FlowRunKind::ClearBreak(_) => out.push('\n'),
            ibis_doc_model::FlowRunKind::Tab => out.push('\t'),
            _ => {}
        }
    }
    out
}

/// The text of a heading the paragraph is: one of the heading styles, or a Setext heading kept as written (a line of text under a line of `=` or `-`, 4.3 of CommonMark).
fn heading_text(p: &FlowParagraph) -> Option<String> {
    if is_heading(p) {
        return Some(visible_text(p).trim().to_string());
    }
    if p.style.as_deref() == Some(super::SOURCE_STYLE_ID) {
        let text = visible_text(p);
        let mut lines = text.split('\n');
        let (first, under) = (lines.next()?, lines.next()?);
        let under = under.trim();
        if lines.next().is_none() && !first.trim().is_empty() && !under.is_empty() && (under.bytes().all(|b| b == b'=') || under.bytes().all(|b| b == b'-')) && !first.starts_with("    ") {
            return Some(first.trim().to_string());
        }
    }
    None
}

/// Give each heading of the body that has no id of its own the id GitHub gives it (the bookmark of its paragraph, which the links `[..](#id)` go to).
pub(super) fn assign(body: &mut [Block]) {
    let mut taken: HashSet<String> = HashSet::new();
    each_paragraph(body, &mut |p| taken.extend(tag_names(p)));
    for block in body.iter() {
        if let Block::Paragraph(p) = block {
            if heading_text(p).is_some() {
                taken.extend(p.bookmarks.iter().cloned());
            }
        }
    }
    let mut repeats: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for block in body.iter_mut() {
        let Block::Paragraph(p) = block else { continue };
        let Some(text) = heading_text(p).filter(|_| p.bookmarks.is_empty()) else { continue };
        let base = slug(&text);
        if base.is_empty() {
            continue;
        }
        let mut id = base.clone();
        let count = repeats.entry(base.clone()).or_insert(0);
        while taken.contains(&id) {
            *count += 1;
            id = format!("{base}-{count}");
        }
        taken.insert(id.clone());
        p.bookmarks.push(id);
    }
    // The names of `<a name>` and `<a id>` are bookmarks of their paragraphs too (after the heading's own id, which stays the first: the one a save would write).
    each_paragraph(body, &mut |p| {
        for name in tag_names(p) {
            if !p.bookmarks.contains(&name) {
                p.bookmarks.push(name);
            }
        }
    });
}

/// The names the anchor tags (`<a name="x">`, `<a id="x">`, kept as written in hidden runs) of a paragraph give.
pub(super) fn tag_names(p: &FlowParagraph) -> Vec<String> {
    let mut names = Vec::new();
    for run in &p.runs {
        if run.format.hidden != Some(true) {
            continue;
        }
        let ibis_doc_model::FlowRunKind::Text(t) = &run.kind else {
            continue;
        };
        let mut pos = 0usize;
        while pos < t.len() {
            let rest = &t[pos..];
            if rest.starts_with('<') {
                if let Some((len, name)) = super::hidden::anchor_tag(rest) {
                    names.push(name);
                    pos += len;
                    continue;
                }
                if let Some(tag) = super::html::parse_html_tag(rest) {
                    if !tag.is_closing && tag.name == "a" {
                        if let Some(name) = tag.attr("name").or_else(|| tag.attr("id")).filter(|s| !s.is_empty()) {
                            names.push(name.to_string());
                        }
                    }
                    pos += tag.len;
                    continue;
                }
            }
            pos += rest.chars().next().unwrap().len_utf8();
        }
    }
    names
}

/// Every paragraph of the blocks, those of the cells of tables too.
fn each_paragraph(blocks: &mut [Block], f: &mut dyn FnMut(&mut FlowParagraph)) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => f(p),
            Block::Table(t) => {
                // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING levels in a document that is read
                for cell in t.rows.iter_mut().flat_map(|row| row.cells.iter_mut()) {
                    each_paragraph(&mut cell.blocks, f);
                }
            }
        }
    }
}

/// The name a link `(#name)` goes to: the percent-encoded bytes decoded (`%E6%A6%82` is 概), as a browser reads a fragment.
pub(super) fn link_target(name: &str) -> String {
    if !name.contains('%') {
        return name.to_string();
    }
    let bytes = name.as_bytes();
    // limit-ok: the target of a link of the text in memory; the decoded bytes are no more than the text's
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%' && i + 2 < bytes.len() && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| name.to_string())
}
