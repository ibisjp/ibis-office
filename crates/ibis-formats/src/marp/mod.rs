// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Marp decks (GitHub #404): a Markdown file whose front matter says `marp: true` is a presentation. It is opened on the presentation screen,
//! saved back as Markdown (`write`) and exported as a .pptx.
//!
//! Every way of opening a file asks [`is_marp`] (through [`crate::Kind::of_file`] and [`crate::markdown::open_markdown_file`]), so a deck opens
//! as a presentation from the Open dialog, a drop, the recent files, the command line, the MCP server and the Web alike.

pub mod build;
pub mod handout;
pub mod loss;
pub mod parse;
pub mod themes;
pub mod write;

use std::sync::Arc;

use crate::{Error, Opened};

/// How many bytes of a file are read to tell whether it is a Marp deck (its front matter is at the start).
pub const HEAD_BYTES: usize = 64 * 1024;

/// Whether the Markdown `data` (its start is enough) is a presentation: its front matter says `marp: true` (the boolean of YAML: `marp: "true"`, `marp:true`
/// and `Marp: true` are not, as Marp's own tools read it), or, as the decks of #404's proposal do, `slides: true`, `type: presentation` or `type: slides`.
/// A byte order mark and CRLF line ends are allowed.
pub fn is_marp(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let head = &data[..data.len().min(HEAD_BYTES)];
    // (The start of the file cut at a character's middle: what is valid before it is read.)
    let text = match std::str::from_utf8(head) {
        Ok(text) => text,
        Err(e) => std::str::from_utf8(&head[..e.valid_up_to()]).unwrap_or(""),
    };
    let front = parse::front_matter(text);
    if front.range.is_none() {
        return false;
    }
    front.get("marp").is_some_and(parse::is_yaml_true)
        || front.get("slides").is_some_and(parse::is_yaml_true)
        || front.get("type").is_some_and(|t| matches!(parse::scalar(t).as_str(), "presentation" | "slides"))
}

/// Open the Marp deck `data` (UTF-8 Markdown): a presentation of its slides, made on the blank presentation (whose package saving writes the .pptx),
/// its pictures read from `base_dir`. The presentation keeps where it came from (`Presentation::marp`) for saving it as Markdown.
pub fn open(data: &[u8], base_dir: Option<&std::path::Path>) -> Result<Opened, Error> {
    let raw = std::str::from_utf8(data).map_err(|_| Error::new("Markdown ファイルが UTF-8 ではありません"))?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut blank = crate::save::open(crate::new_file::new_presentation()?)?;
    let mut origin = build::build_with_source(text, base_dir, &mut blank.presentation, Some(&blank.source));
    // The slides are written to a package and read back, so that the deck's file is its own (its theme, slides and pictures parts of it) and a
    // later save writes only what is changed. A new slide of a package takes its layout's background: the slides' own are put back after.
    let backgrounds: Vec<ibis_doc_model::Fill> = blank.presentation.slides.iter().map(|s| s.background.clone()).collect();
    let layouts = blank.presentation.layouts.clone();
    for slide in &mut blank.presentation.slides {
        if let Some(layout) = slide.layout.and_then(|id| layouts.iter().find(|l| l.id == id)) {
            slide.background = layout.background.clone();
        }
    }
    let bytes = blank.source.save(&blank.presentation, crate::SaveOptions::default())?;
    let mut opened = crate::save::open(bytes)?;
    if opened.presentation.slides.len() != origin.slides.len() {
        return Err(Error::new("Marp のスライドを組み立てられませんでした"));
    }
    // The slides and shapes read back are those built, in the same order: their roles go with them.
    for ((slide, own), background) in opened.presentation.slides.iter_mut().zip(&mut origin.slides).zip(backgrounds) {
        slide.background = background;
        let built = &own.built;
        own.roles = own.roles.iter().filter_map(|(id, role)| built.shapes.iter().position(|s| s.id == *id).and_then(|i| slide.shapes.get(i)).map(|s| (s.id, *role))).collect();
        own.diagrams = own.diagrams.iter().filter_map(|(id, lang, src)| built.shapes.iter().position(|s| s.id == *id).and_then(|i| slide.shapes.get(i)).map(|s| (s.id, lang.clone(), src.clone()))).collect();
        own.id = slide.id;
        own.built = slide.clone();
    }
    opened.presentation.marp = Some(Arc::new(origin));
    opened.source.set_raw_markdown(raw);
    Ok(opened)
}

/// Slide `slide` of `presentation` (a Marp deck) as `open` makes every slide of a deck it opens: the deck written to its own package by `source` and read
/// back, under the model's ids, with the slide's background and layout as they are (`open` puts the built background back too) and its pictures on the
/// deck's own media. A slide built from a Markdown fragment (`build::build_single_slide`, the MCP's `pptx_replace_slide_markdown`) is so the slide that
/// reading the deck's Markdown again gives, and saving the deck as its Markdown does not take it for an edit the Markdown cannot say (K0284 `loss`).
/// None when the slide does not read back shape for shape (the caller keeps the slide as built).
pub fn as_opened(source: &crate::Source, presentation: &ibis_doc_model::Presentation, slide: ibis_doc_model::SlideId) -> Option<ibis_doc_model::Slide> {
    use ibis_doc_model::ShapeKind;
    let index = presentation.slide_index(slide)?;
    let now = &presentation.slides[index];
    // A deck that cannot be written or read back keeps the slide as built: saving it as its Markdown then asks (lists the slide), nothing is lost unasked.
    let read = match source.save(presentation, crate::SaveOptions::default()).and_then(crate::save::open) {
        Ok(read) => read.presentation,
        Err(err) => {
            log::warn!("the replaced Marp slide is not read back: {err}");
            return None;
        }
    };
    let again = read.slides.get(index).filter(|s| s.shapes.len() == now.shapes.len())?;
    let ids = again.shapes.iter().zip(&now.shapes).map(|(r, n)| (r.id, n.id)).collect();
    let mut out = crate::save::renumbered(again, slide, &ids);
    out.background = now.background.clone();
    out.layout = now.layout;
    for (shape, was) in out.shapes.iter_mut().zip(&now.shapes) {
        // A picture read back names the read package's media: the deck's own media of the same bytes, else the picture as it was.
        if let ShapeKind::Picture(picture) = &mut shape.kind {
            let data = read.media(picture.media).map(|m| m.data.clone());
            match data.and_then(|d| presentation.media.iter().find(|m| m.data == d)) {
                Some(own) => picture.media = own.id,
                None => shape.kind = was.kind.clone(),
            }
        }
    }
    Some(out)
}
