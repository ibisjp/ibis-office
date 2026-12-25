// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a content control's `w:dataBinding` (ECMA-376 Part 1 §17.5.2.6) names: a property of `docProps/core.xml` or `docProps/app.xml`, or an element of a custom XML part (K0434).

use ibis_doc_model::DocProperties;
use ibis_doc_model::bound_controls::BoundTo;
use ibis_ooxml::{NodeId, XmlDocument};

/// The ids Word gives the two parts of properties, the same in every file.
const CORE_STORE: &str = "{6C3C8BC8-F283-45AE-878A-BAB7291924A1}";
const APP_STORE: &str = "{6668398D-A668-4E3E-A5EB-62B293D839F1}";

/// The property that the path `xpath` of store item `store` names and what `properties` says there; no `BoundTo` for one that is shown only (who saved the file last).
pub(crate) fn property(store: &str, xpath: &str, properties: &DocProperties) -> Option<(Option<BoundTo>, Option<String>)> {
    let name = xpath.rsplit('/').next()?.split('[').next()?.rsplit(':').next()?;
    let p = properties;
    let (to, text) = if store.eq_ignore_ascii_case(CORE_STORE) {
        match name {
            "creator" => (BoundTo::Creator, &p.creator),
            "title" => (BoundTo::Title, &p.title),
            "subject" => (BoundTo::Subject, &p.subject),
            "keywords" => (BoundTo::Keywords, &p.keywords),
            "description" => (BoundTo::Description, &p.description),
            "category" => (BoundTo::Category, &p.category),
            "contentStatus" => (BoundTo::ContentStatus, &p.content_status),
            "lastModifiedBy" => return Some((None, p.last_modified_by.clone())),
            _ => return None,
        }
    } else if store.eq_ignore_ascii_case(APP_STORE) {
        match name {
            "Company" => (BoundTo::Company, &p.company),
            "Manager" => (BoundTo::Manager, &p.manager),
            _ => return None,
        }
    } else {
        return None;
    };
    Some((Some(to), text.clone()))
}

/// The element `xpath` names in `doc`, and the attribute of it when the path ends in one. The paths Word writes: from the root, each step a name with its number (`/ns0:data[1]/ns0:item[1]`).
fn find(doc: &XmlDocument, xpath: &str, prefixes: &str) -> Option<(NodeId, Option<String>)> {
    let mut at = XmlDocument::ROOT;
    let mut steps = xpath.trim().strip_prefix('/')?.split('/').peekable();
    while let Some(step) = steps.next() {
        if let Some(name) = step.strip_prefix('@') {
            return (steps.peek().is_none() && at != XmlDocument::ROOT).then(|| (at, Some(name.rsplit(':').next().unwrap_or(name).to_string())));
        }
        let (name, number) = match step.split_once('[') {
            Some((name, rest)) => (name, rest.strip_suffix(']')?.trim().parse::<usize>().ok()?),
            None => (step, 1),
        };
        let (namespace, local) = match name.split_once(':') {
            Some((prefix, local)) => (Some(namespace(prefixes, prefix)?), local),
            None => (None, name),
        };
        at = doc.elements(at).filter(|&n| doc.local_name(n) == local && doc.namespace(n).filter(|ns| !ns.is_empty()) == namespace).nth(number.checked_sub(1)?)?;
    }
    (at != XmlDocument::ROOT).then_some((at, None))
}

/// The namespace of `prefix` in a `w:prefixMappings` (`xmlns:ns0='...' xmlns:ns1="..."`).
fn namespace<'a>(mappings: &'a str, prefix: &str) -> Option<&'a str> {
    let mut rest = mappings;
    while let Some((name, after)) = rest.split_once('=') {
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        let (value, next) = after[1..].split_once(quote)?;
        if name.trim().strip_prefix("xmlns:") == Some(prefix) {
            return Some(value);
        }
        rest = next;
    }
    None
}

/// The words the path names, `None` when there is no such element or it holds elements.
pub(crate) fn text(doc: &XmlDocument, xpath: &str, prefixes: &str) -> Option<String> {
    let (element, attribute) = find(doc, xpath, prefixes)?;
    match attribute {
        Some(name) => doc.attr_local(element, &name).map(str::to_string),
        None => doc.elements(element).next().is_none().then(|| doc.text(element)),
    }
}

/// Put `text` there.
pub(crate) fn set_text(doc: &mut XmlDocument, xpath: &str, prefixes: &str, text: &str) {
    match find(doc, xpath, prefixes) {
        Some((element, Some(local))) => {
            if let Some(name) = doc.attributes(element).iter().map(|a| a.name.clone()).find(|n| n.rsplit(':').next() == Some(local.as_str())) {
                doc.set_attr(element, &name, text);
            }
        }
        Some((element, None)) => doc.set_text(element, text),
        None => {}
    }
}

/// The custom XML part whose store item (`ds:itemID` of its properties) is `store`.
pub(crate) fn part_of_store(package: &crate::package::Package, store: &str) -> Option<String> {
    let names = package.names();
    names.into_iter().filter(|n| n.starts_with("customXml/") && n.ends_with(".xml") && !n.contains("/_rels/")).find(|part| {
        package.relationships(part).unwrap_or_default().values().filter(|r| !r.external && r.kind.ends_with("/customXmlProps")).any(|r| {
            let Ok(xml) = package.read_xml(&r.target) else { return false };
            let Ok(doc) = roxmltree::Document::parse(&xml) else { return false };
            doc.root_element().attributes().any(|a| a.name() == "itemID" && a.value().eq_ignore_ascii_case(store))
        })
    })
}
