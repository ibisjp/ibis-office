// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A setting written twice in a .docx (#451: scripts that add a `w:tcW` without taking out the one that is there). Word takes the elements one after the other, each as settings of its
//! own: the later one wins, and what it does not say stays from the one before. So a file that has any is read as the file that says the same once (`story_xml`), and is changed as
//! that file too when it is saved (`Package::set_xml_reader`); a part that is not changed is written back as it was.
//!
//! What each element does when it comes again was read from Word 16.0.20625 (its object model, 46 documents, 2026-12-16; tasks/doc/test-design/issue-451.md).

use ibis_ooxml::{NodeId, XmlDocument};

/// Elements that hold settings. One that comes again goes on where the first one left off.
const GROUPS: &[&str] = &[
    "pPr", "rPr", "tcPr", "trPr", "tblPr", "tblPrEx", "sectPr", "pBdr", "tcBorders", "tblBorders", "pgBorders", "tcMar", "tblCellMar", "tabs", "numPr",
];

/// Settings of several attributes, each a setting of its own: those the later element does not have stay. Any other element is one setting, and the later one is the whole of it
/// (`w:color`, `w:shd`, a border, `w:tcW`, `w:trHeight`: a later one without `w:hRule` is "at least", whatever the earlier one said).
const BY_ATTRIBUTE: &[&str] = &["rFonts", "ind", "spacing", "u", "lang", "pgSz", "pgMar", "cols", "docGrid", "framePr", "tblpPr"];

/// Elements a group has several of, none of them a setting said again: the parts a section refers to, and the revisions.
const SEVERAL: &[&str] = &["headerReference", "footerReference", "ins", "del", "moveFrom", "moveTo", "cellIns", "cellDel", "cellMerge"];

/// What a later attribute does away with in the earlier ones: the same setting said in another way.
const REPLACES: &[(&str, &str, &[&str])] = &[
    ("rFonts", "ascii", &["asciiTheme"]),
    ("rFonts", "hAnsi", &["hAnsiTheme"]),
    ("rFonts", "eastAsia", &["eastAsiaTheme"]),
    ("rFonts", "cs", &["cstheme"]),
    ("ind", "firstLine", &["hanging", "hangingChars", "firstLineChars"]),
    ("ind", "firstLineChars", &["hanging", "hangingChars", "firstLine"]),
    ("ind", "hanging", &["firstLine", "firstLineChars", "hangingChars"]),
    ("ind", "hangingChars", &["firstLine", "firstLineChars", "hanging"]),
    ("ind", "left", &["start", "leftChars", "startChars"]),
    ("ind", "start", &["left", "leftChars", "startChars"]),
    ("ind", "right", &["end", "rightChars", "endChars"]),
    ("ind", "end", &["right", "rightChars", "endChars"]),
    // The rule is the line's: a later `w:line` without one is a multiple.
    ("spacing", "line", &["lineRule"]),
];

/// An XML part of a document, with each setting once.
pub(crate) fn story_xml(xml: String) -> String {
    if !repeats(&xml) {
        return xml;
    }
    // A part that cannot be parsed is refused by the reader, with its reason.
    let Ok(mut doc) = XmlDocument::parse(xml.as_bytes()) else { return xml };
    merge(&mut doc);
    // #499: XML this program wrote (`to_bytes`, UTF-8).
    String::from_utf8(doc.to_bytes()).unwrap_or(xml)
}

/// The tree `doc` of a part of these bytes, as `story_xml` gives it: for the writer (`Package::set_xml_reader`).
pub(crate) fn once(bytes: &[u8], doc: &mut XmlDocument) {
    // (Text in another encoding is not looked through: a tree that says nothing twice comes out as it was.)
    if ibis_ooxml::xml::decode(bytes).map_or(true, |text| repeats(&text)) {
        merge(doc);
    }
}

/// Whether any group has an element twice, or a holder a group twice: a pass over the tags, so that the files that have none (nearly all) are not parsed twice.
fn repeats(xml: &str) -> bool {
    let bytes = xml.as_bytes();
    // For each open element: whether it is a group, and the settings seen in it so far.
    let mut open: Vec<(bool, Vec<&str>)> = Vec::new();
    let mut at = 0;
    while let Some(lt) = bytes[at..].iter().position(|b| *b == b'<').map(|p| at + p) {
        let rest = &xml[lt..];
        let skip = |end: &str| rest.find(end).map(|p| lt + p + end.len());
        if rest.starts_with("<!--") || rest.starts_with("<![CDATA[") || rest.starts_with("<?") || rest.starts_with("<!") {
            let end = if rest.starts_with("<!--") { "-->" } else if rest.starts_with("<![CDATA[") { "]]>" } else if rest.starts_with("<?") { "?>" } else { ">" };
            let Some(next) = skip(end) else { return false };
            at = next;
            continue;
        }
        // The tag's end, outside the attributes' values.
        let mut quote = None;
        let Some(gt) = bytes[lt..].iter().position(|b| match (quote, *b) {
            (Some(q), b) if b == q => {
                quote = None;
                false
            }
            (None, b'"' | b'\'') => {
                quote = Some(*b);
                false
            }
            (None, b'>') => true,
            _ => false,
        }) else {
            return false;
        };
        let tag = &xml[lt + 1..lt + gt];
        at = lt + gt + 1;
        if tag.starts_with('/') {
            open.pop();
            continue;
        }
        let name = tag.split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("");
        let local = name.rsplit(':').next().unwrap_or(name);
        let group = GROUPS.contains(&local);
        if let Some((parent_is_group, seen)) = open.last_mut()
            && (group || *parent_is_group && !SEVERAL.contains(&local))
        {
            // (A stop is the setting of its place: the rest of the tag after `pos`.)
            let key = if local == "tab" { tag.split_once(":pos=").and_then(|(_, r)| r.split(['"', '\'']).nth(1)).unwrap_or(name) } else { name };
            if seen.contains(&key) {
                return true;
            }
            seen.push(key);
        }
        if !tag.ends_with('/') {
            open.push((group, Vec::new()));
        }
    }
    false
}

/// Each setting of the part once, in the first of the elements that have it. The groups that are emptied stay where they are: what is read is found again by its place among its
/// siblings (`element_path`).
fn merge(doc: &mut XmlDocument) {
    let Some(root) = doc.root_element() else { return };
    for holder in std::iter::once(root).chain(doc.descendants(root)) {
        // (A group is put together where it is held, with what is in it.)
        if doc.is_element(holder) && !GROUPS.contains(&doc.local_name(holder)) {
            merge_groups(doc, holder);
        }
    }
}

fn elements(doc: &XmlDocument, of: NodeId) -> Vec<NodeId> {
    doc.elements(of).collect()
}

fn merge_groups(doc: &mut XmlDocument, holder: NodeId) {
    let mut first: Vec<NodeId> = Vec::new();
    for e in elements(doc, holder) {
        if !GROUPS.contains(&doc.local_name(e)) {
            continue;
        }
        match first.iter().copied().find(|f| doc.name(*f) == doc.name(e)) {
            Some(into) => take_group(doc, into, e),
            None => {
                first.push(e);
                settle(doc, e);
            }
        }
    }
}

/// Puts the settings of `group` together among themselves.
fn settle(doc: &mut XmlDocument, group: NodeId) {
    let mut kept: Vec<NodeId> = Vec::new();
    for e in elements(doc, group) {
        take(doc, &mut kept, e);
    }
}

/// Moves what `from` holds into `into`, the group of the same name before it.
fn take_group(doc: &mut XmlDocument, into: NodeId, from: NodeId) {
    let mut kept = elements(doc, into);
    for e in elements(doc, from) {
        let before = kept.len();
        take(doc, &mut kept, e);
        if kept.len() > before {
            doc.detach(e);
            let end = doc.children(into).len();
            doc.insert(into, end, e);
        }
    }
}

/// One more element `e` of a group whose elements so far are `kept`: added to them if it is new, or else put into the one that is there and taken out.
fn take(doc: &mut XmlDocument, kept: &mut Vec<NodeId>, e: NodeId) {
    let name = doc.local_name(e).to_string();
    let group = GROUPS.contains(&name.as_str());
    let same = |doc: &XmlDocument, k: NodeId| {
        // (By the whole name: `w:shadow` and `w14:shadow` are two settings.)
        doc.name(k) == doc.name(e)
            && !SEVERAL.contains(&name.as_str())
            // The stops of a paragraph are settings each of its own place.
            && (name != "tab" || doc.attr_local(k, "pos") == doc.attr_local(e, "pos"))
    };
    let Some(there) = kept.iter().copied().find(|k| same(doc, *k)) else {
        if group {
            settle(doc, e);
        }
        kept.push(e);
        return;
    };
    if group {
        take_group(doc, there, e);
    } else if BY_ATTRIBUTE.contains(&name.as_str()) {
        // Remove attributes from the earlier element replaced by any attribute of `e` first, then apply all attributes of `e`.
        // Doing both in one pass would drop an attribute of `e` itself when it precedes the replacing attribute (e.g. `w:lineRule` before `w:line`).
        let attrs = doc.attributes(e).to_vec();
        for a in &attrs {
            let local = a.name.rsplit(':').next().unwrap_or(&a.name);
            let gone: Vec<&str> = REPLACES.iter().filter(|(of, by, _)| *of == name && *by == local).flat_map(|(_, _, gone)| gone.iter().copied()).collect();
            let old: Vec<String> = doc.attributes(there).iter().map(|o| o.name.clone()).filter(|o| gone.contains(&o.rsplit(':').next().unwrap_or(o))).collect();
            for o in old {
                doc.remove_attr(there, &o);
            }
        }
        for a in &attrs {
            doc.set_attr(there, &a.name, &a.value);
        }
        // The columns of a `w:cols` of unlike widths: the later ones, if it says any.
        let columns = elements(doc, e);
        if !columns.is_empty() {
            for old in elements(doc, there) {
                doc.detach(old);
            }
            for (at, c) in columns.into_iter().enumerate() {
                doc.detach(c);
                doc.insert(there, at, c);
            }
        }
    } else {
        let at = doc.parent(there).and_then(|p| Some((p, doc.children(p).iter().position(|c| *c == there)?)));
        if let Some((parent, index)) = at {
            doc.detach(e);
            doc.detach(there);
            doc.insert(parent, index.min(doc.children(parent).len()), e);
            if let Some(k) = kept.iter_mut().find(|k| **k == there) {
                *k = e;
            }
        }
        return;
    }
    doc.detach(e);
}
