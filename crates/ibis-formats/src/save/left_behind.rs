// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What an edit took out of the document, taken out of the saved file too (K0372, K0374): who opens the file as a ZIP finds no text that was replaced, no picture that was deleted.
//! Called at the end of every save that changed anything, for the three formats. What Office leaves in its own files was measured with `scripts/corpus/k0372_left_behind_win.ps1`
//! (2026-12-24): of a deleted slide, sheet, picture, comment, note or cell's text, nothing. A pivot table's cache keeps the values of its source until it is refreshed, in Excel too.

use std::collections::HashSet;

use ibis_doc_model::Presentation;
use ibis_ooxml::{NodeId, Package, Relationship, XmlDocument};

use super::{SourceMap, xlsx};
use crate::Error;

const THUMBNAIL: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail";

pub(super) fn take_out(package: &mut Package, original: &Package, map: &SourceMap, current: &Presentation) -> Result<(), Error> {
    if !package.differs_from(original) {
        return Ok(());
    }
    // The picture of the first page as it was (Office makes it again when it saves).
    for r in package.relationships("")?.into_iter().filter(|r| r.kind == THUMBNAIL) {
        package.remove_relationship("", &r.id)?;
    }
    if let SourceMap::Document(map) = map {
        notes_and_comments(package, original, &map.body_part)?;
    }
    package.drop_left_behind(original)?;
    match map {
        SourceMap::Workbook(map) => xlsx::empty_unused_strings(package, map, current)?,
        SourceMap::Presentation(_) => slide_titles(package, original)?,
        SourceMap::Document(_) => {}
    }
    Ok(())
}

/// The elements `local` in the tree of `doc`.
fn all(doc: &XmlDocument, local: &str) -> Vec<NodeId> {
    doc.descendants(XmlDocument::ROOT).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == local).collect()
}

/// A document's footnotes, endnotes and comments whose reference went with the text it was in.
fn notes_and_comments(package: &mut Package, original: &Package, body: &str) -> Result<(), Error> {
    const KINDS: [(&str, &str, &str); 3] = [("/footnotes", "footnote", "footnoteReference"), ("/endnotes", "endnote", "endnoteReference"), ("/comments", "comment", "commentReference")];
    if !package.is_changed(body) {
        return Ok(());
    }
    let references = |package: &Package| -> Result<Vec<HashSet<String>>, Error> {
        // limit-ok: one for each of the three kinds above
        let mut found = vec![HashSet::new(); KINDS.len()];
        let mut parts = vec![body.to_string()];
        // (A comment may be in a note, and any of them in a header's old file.)
        parts.extend(package.relationships(body)?.iter().filter(|r| ["/footnotes", "/endnotes", "/header", "/footer"].iter().any(|k| r.kind.ends_with(k))).filter_map(|r| r.target_part(body)));
        for part in parts.iter().filter(|p| package.contains(p)) {
            let doc = package.xml(part)?;
            for (found, (_, _, reference)) in found.iter_mut().zip(KINDS) {
                found.extend(all(&doc, reference).into_iter().filter_map(|n| doc.attr_local(n, "id").map(str::to_string)));
            }
        }
        Ok(found)
    };
    let part_of = |rels: &[Relationship], kind: &str| rels.iter().find(|r| r.kind.ends_with(kind)).and_then(|r| r.target_part(body));
    let was = references(original)?;
    let rels = package.relationships(body)?;
    for (i, (kind, element, _)) in KINDS.into_iter().enumerate() {
        // (Read again for each kind: a comment in a note goes with the note.)
        let now = references(package)?;
        let gone: HashSet<&String> = was[i].difference(&now[i]).collect();
        let Some(part) = part_of(&rels, kind).filter(|p| !gone.is_empty() && package.contains(p)) else { continue };
        let mut paragraphs = HashSet::new();
        let doc = package.xml_mut(&part)?;
        for e in all(doc, element) {
            if doc.attr_local(e, "id").is_some_and(|id| gone.contains(&id.to_string())) {
                paragraphs.extend(doc.descendants(e).into_iter().filter_map(|n| doc.attr_local(n, "paraId").map(str::to_string)));
                doc.detach(e);
            }
        }
        if element != "comment" {
            continue;
        }
        // What the newer parts say of the comments that went.
        let mut durable = HashSet::new();
        for (kind, element) in [("/commentsExtended", "commentEx"), ("/commentsIds", "commentId"), ("/commentsExtensible", "commentExtensible")] {
            let Some(part) = part_of(&rels, kind).filter(|p| package.contains(p)) else { continue };
            let doc = package.xml_mut(&part)?;
            for e in all(doc, element) {
                if doc.attr_local(e, "paraId").is_some_and(|p| paragraphs.contains(p)) || doc.attr_local(e, "durableId").is_some_and(|d| durable.contains(d)) {
                    durable.extend(doc.attr_local(e, "durableId").map(str::to_string));
                    doc.detach(e);
                }
            }
        }
    }
    Ok(())
}

/// docProps/app.xml lists the slides' titles: without a slide, or with another title, the list goes (it may be left out, and PowerPoint makes it again).
fn slide_titles(package: &mut Package, original: &Package) -> Result<(), Error> {
    const APP: &str = "docProps/app.xml";
    let title = |package: &Package, part: &str| -> Result<Vec<String>, Error> {
        let doc = package.xml(part)?;
        let is_title = |sp: NodeId| doc.descendants(sp).into_iter().any(|n| doc.is_element(n) && doc.local_name(n) == "ph" && matches!(doc.attr(n, "type"), Some("title" | "ctrTitle")));
        Ok(all(&doc, "sp").into_iter().filter(|&sp| is_title(sp)).map(|sp| doc.descendants(sp).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "t").map(|n| doc.text(n)).collect()).collect())
    };
    if !package.contains(APP) {
        return Ok(());
    }
    let slides: Vec<&str> = original.names().filter(|n| n.starts_with("ppt/slides/") && !n.ends_with(".rels")).collect();
    let mut same = true;
    for slide in slides {
        same = same && package.contains(slide) && (!package.is_changed(slide) || title(original, slide)? == title(package, slide)?);
    }
    if !same {
        let doc = package.xml_mut(APP)?;
        for n in all(doc, "HeadingPairs").into_iter().chain(all(doc, "TitlesOfParts")) {
            doc.detach(n);
        }
    }
    Ok(())
}
