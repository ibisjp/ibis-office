// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A content control that holds text only (`w:text`, `w:date`, a list), with a link, a field, a picture... put in it (K0433): Word says that the file is damaged and does not open it. Such a control
//! is written as a rich text one: its kind and its binding go; its name, its number and what it holds stay. Measured with 132 files made by hand (Windows Word 16.0.20625, 2026-12-25); the samples of
//! the tests are in `test/fixtures/k0433/`.

use std::collections::HashSet;

use ibis_ooxml::{NodeId, Package, XmlDocument};

use crate::Error;

/// The kinds that hold text only (`w:picture`: a picture only). A check box, a group and a gallery hold anything.
const TEXT_ONLY: [&str; 5] = ["text", "date", "comboBox", "dropDownList", "picture"];

/// What Word refuses in one. What it takes: letters and their format, `w:tab`, `w:br`, `w:cr`, the two hyphens, formulas, tracked changes, `w:smartTag`, `w:customXml`, the marks of a comment's range
/// and of a permission, the marks of the spelling. A bookmark is refused in the paragraph, not between the control and its paragraph.
const REFUSED: [&str; 15] =
    ["hyperlink", "fldSimple", "fldChar", "drawing", "pict", "object", "ruby", "sym", "bookmarkStart", "bookmarkEnd", "pgNum", "ptab", "commentReference", "footnoteReference", "endnoteReference"];

/// The controls Word would not open made rich text ones, in the parts of a Word document that were written again: their names (the title, else the tag, else what they hold), one for a control.
/// A control that is as the file had it is not looked at.
pub(super) fn make_rich(package: &mut Package, original: &Package) -> Result<Vec<String>, Error> {
    let parts: Vec<String> = package.names().filter(|n| n.starts_with("word/") && n.ends_with(".xml") && !n.contains("/_rels/")).filter(|n| package.is_changed(n)).map(str::to_string).collect();
    let mut names = Vec::new();
    let mut said = HashSet::new();
    for part in parts {
        let doc = package.xml(&part)?;
        let refused: Vec<NodeId> = controls(&doc).into_iter().filter(|&n| is_refused(&doc, n)).collect();
        if refused.is_empty() {
            continue;
        }
        let had: HashSet<String> = match original.contains(&part) {
            true => original.xml(&part).map(|doc| controls(&doc).into_iter().map(|n| written(&doc, n)).collect()).unwrap_or_default(),
            false => HashSet::new(),
        };
        let paths: Vec<Vec<u32>> = refused.into_iter().filter(|&n| !had.contains(&written(&doc, n))).map(|n| doc.element_path(n)).collect();
        if paths.is_empty() {
            continue;
        }
        let doc = package.xml_mut(&part)?;
        for path in paths {
            let Some(control) = doc.by_path(&path) else { continue };
            let Some(properties) = doc.child(control, "sdtPr") else { continue };
            let value = |name: &str| doc.child(properties, name).and_then(|n| doc.attr_local(n, "val")).filter(|v| !v.is_empty()).map(str::to_string);
            let name = value("alias").or_else(|| value("tag")).unwrap_or_else(|| shown(doc, control));
            // (A text box is written twice, `mc:Choice` and `mc:Fallback`, with the same controls.)
            if said.insert(value("id").unwrap_or_else(|| name.clone())) {
                names.push(name);
            }
            for n in doc.elements(properties).collect::<Vec<_>>() {
                if TEXT_ONLY.contains(&doc.local_name(n)) || is_binding(doc, n) {
                    doc.detach(n);
                }
            }
        }
    }
    Ok(names)
}

fn controls(doc: &XmlDocument) -> Vec<NodeId> {
    doc.descendants(XmlDocument::ROOT).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "sdt").collect()
}

/// `w:dataBinding` makes a control one of text, whatever its kind; the `w15:dataBinding` of a rich text control does not.
fn is_binding(doc: &XmlDocument, n: NodeId) -> bool {
    doc.local_name(n) == "dataBinding" && doc.namespace(n).is_none_or(|ns| !ns.ends_with("/2012/wordml"))
}

/// Whether Word would say that the file is damaged because of what `control` holds.
fn is_refused(doc: &XmlDocument, control: NodeId) -> bool {
    let (Some(properties), Some(content)) = (doc.child(control, "sdtPr"), doc.child(control, "sdtContent")) else { return false };
    let has = |name: &str| doc.child(properties, name).is_some();
    let text_only = TEXT_ONLY.iter().any(|kind| has(kind)) || !has("checkbox") && doc.elements(properties).any(|n| is_binding(doc, n));
    if !text_only {
        return false;
    }
    let blocks = |name: &str| doc.elements(content).filter(|&n| doc.local_name(n) == name).count();
    if blocks("p") > 1 || blocks("p") == 1 && blocks("tbl") > 0 {
        return true;
    }
    doc.descendants(content).into_iter().filter(|&n| n != content && doc.is_element(n)).any(|n| match doc.local_name(n) {
        // One around a paragraph is let be, one in the line is not.
        "sdt" => !doc.descendants(n).into_iter().any(|m| doc.is_element(m) && doc.local_name(m) == "p"),
        "bookmarkStart" | "bookmarkEnd" => doc.parent(n) != Some(content) || blocks("p") == 0,
        "drawing" | "pict" if has("picture") => false,
        name => REFUSED.contains(&name),
    })
}

/// The letters a control holds, the first of them.
fn shown(doc: &XmlDocument, control: NodeId) -> String {
    doc.descendants(control).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "t").map(|n| doc.text(n)).collect::<String>().chars().take(30).collect()
}

/// An element as one text, the same for the same element of two trees.
fn written(doc: &XmlDocument, element: NodeId) -> String {
    let mut out = String::new();
    for n in doc.descendants(element) {
        if doc.is_element(n) {
            out.push_str(&format!("<{}/{}", doc.element_path(n).len(), doc.name(n)));
            for a in doc.attributes(n) {
                out.push_str(&format!(" {a:?}"));
            }
            if doc.elements(n).next().is_none() {
                out.push_str(&format!(">{}", doc.text(n)));
            }
        }
    }
    out
}
