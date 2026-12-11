// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! スライドの貼り付け from another file (貼り付け先のテーマを使用): the
//! slide part copied from the other package with what it holds (pictures,
//! media, charts and their workbooks, SmartArt parts…, each copied and
//! related anew, the slide's relationship ids renumbered), following a
//! layout of this presentation. Its notes page and comments stay behind
//! (the notes are written from the model).

use std::collections::HashMap;
use std::sync::Arc;

use ibis_ooxml::{NodeId, Package, XmlDocument};

use super::pptx::{next_part_name, relative};
use crate::Error;

const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_SLIDE_LAYOUT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
/// The slide's `p:ext` naming its threaded comments.
const EXT_COMMENTS: &str = "{6950BFC3-D8DA-4A85-94F7-54DA5524770B}";

/// A slide of another file to paste: that file (as saved when the slide
/// was copied) and the slide's part in it; `keep_source` brings its master
/// (with its layouts and theme) along (元の書式を保持), else it follows a
/// layout of this file (貼り付け先のテーマを使用).
#[derive(Clone, Debug)]
pub struct ForeignSlide {
    pub data: Arc<[u8]>,
    pub part: String,
    pub keep_source: bool,
}

/// Relationships not carried over: the layout (this presentation's is
/// used), the notes page, comments, and customer data (customXml).
fn left_behind(kind: &str) -> bool {
    let name = kind.rsplit('/').next().unwrap_or("");
    matches!(name, "slideLayout" | "notesSlide" | "comments" | "commentAuthors" | "authors" | "customXml" | "customXmlProps")
}

/// Relationships that should never be copied across parts (package-level customer data, comments).
fn unneeded_rel(kind: &str) -> bool {
    let name = kind.rsplit('/').next().unwrap_or("");
    matches!(name, "comments" | "commentAuthors" | "authors" | "customXml" | "customXmlProps")
}

/// Copy part `from` of `src` into `dest` (a new name like it), with the
/// parts it relates to (not those left behind), once each (`copies`).
// limit-ok: walks the XML of a package that `Package::read` checked
fn copy_across(src: &Package, from: &str, dest: &mut Package, copies: &mut HashMap<String, String>) -> Result<String, Error> {
    copy_across_into(src, from, dest, copies, None)
}

/// `copy_across`, the parts put under folder `root` of `dest` where `root` is `Some((theirs, ours))` (`xl` to `ppt`: a workbook's chart in a presentation).
// limit-ok: walks the XML of a package that `Package::read` checked
fn copy_across_into(src: &Package, from: &str, dest: &mut Package, copies: &mut HashMap<String, String>, root: Option<(&str, &str)>) -> Result<String, Error> {
    if let Some(done) = copies.get(from) {
        return Ok(done.clone());
    }
    let named = match root {
        Some((theirs, ours)) if theirs != ours => from.strip_prefix(&format!("{theirs}/")).map_or_else(|| from.to_string(), |rest| format!("{ours}/{rest}")),
        _ => from.to_string(),
    };
    let to = next_part_name(dest, &named);
    copies.insert(from.to_string(), to.clone());
    dest.set_bytes(&to, src.read(from)?);
    if let Some(ct) = src.content_type(from)? {
        dest.set_override(&to, &ct)?;
    }
    let mut renamed: HashMap<String, String> = HashMap::new();
    for rel in src.relationships(from)? {
        if unneeded_rel(&rel.kind) {
            continue;
        }
        let new_id = if rel.external {
            dest.add_relationship(&to, &rel.kind, &rel.target, true)?
        } else {
            let Some(target) = rel.target_part(from) else { continue };
            if !src.contains(&target) {
                continue;
            }
            let copied = copy_across_into(src, &target, dest, copies, root)?;
            dest.add_relationship(&to, &rel.kind, &relative(&to, &copied), false)?
        };
        renamed.insert(rel.id.clone(), new_id);
    }
    // An XML part names its relationships by id: the new ones.
    if ibis_ooxml::package::is_xml_name(&to) {
        let mut doc = dest.xml(&to)?;
        if !renamed.is_empty() {
            rename_ids(&mut doc, &renamed);
        }
        strip_cust_data(&mut doc);
        dest.set_xml(&to, doc);
    }
    Ok(to)
}

/// The part of a chart of another file (`ForeignChart`) copied into `dest`, with what it holds (its workbook, style and colours): its name here.
/// `folder` is the main folder of `dest` (`xl`, `ppt` or `word`): the parts go there, as Office puts a chart pasted from Excel.
pub(crate) fn foreign_chart_part(dest: &mut Package, foreign: &super::ForeignChart, folder: &str) -> Result<String, Error> {
    let src = Package::open(foreign.data.clone())?;
    let theirs = foreign.part.split('/').next().unwrap_or("");
    let part = copy_across_into(&src, &foreign.part, dest, &mut HashMap::new(), Some((theirs, folder)))?;
    // A workbook's chart in a presentation or a document, as PowerPoint and Word paste it with Ctrl+V (W4a, Microsoft 365 on Windows, 2026-12-05):
    // linked to the workbook's file (an external `oleObject` relationship named by the chart's `externalData`, not updated on opening), its
    // references (`Data!$A$2:$A$5`) to that file's sheets; a workbook never saved is linked by the name its window shows (`Book1`, the same
    // measurement). Without even a name, the workbook is kept in the file (embedded).
    if theirs == "xl" && folder != "xl" {
        let target = foreign.path.as_deref().map(file_url).or_else(|| (!foreign.name.is_empty()).then(|| foreign.name.clone()));
        match target {
            Some(target) => {
                let rel = dest.add_relationship(&part, REL_OLE_OBJECT, &target, true)?;
                super::pptx_chart_data::name_workbook(dest, &part, &rel)?;
            }
            None => super::pptx_chart_data::embed_workbook(dest, &part, &format!("{folder}/embeddings/Microsoft_Excel_Worksheet1.xlsx"), foreign.data.clone())?,
        }
    }
    Ok(part)
}

const REL_OLE_OBJECT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject";

/// File `path` as Office names a linked workbook (`file:///C:\dir\book.xlsx` on Windows, `file:///Users/…` elsewhere): a drive's path with its own separators.
fn file_url(path: &std::path::Path) -> String {
    let text = path.display().to_string();
    let windows = text.as_bytes().get(1) == Some(&b':');
    format!("file:///{}", if windows { text.replace('/', "\\") } else { text.trim_start_matches('/').to_string() })
}

/// The sheets of the workbook in `data`, in order (`None` where it is not one).
fn workbook_sheet_names(data: &std::sync::Arc<[u8]>) -> Option<Vec<String>> {
    let src = Package::open(data.clone()).ok()?;
    let doc = src.xml("xl/workbook.xml").ok()?;
    let root = doc.root_element()?;
    let sheets = doc.child(root, "sheets")?;
    Some(doc.elements(sheets).filter(|&e| doc.local_name(e) == "sheet").filter_map(|e| doc.attr(e, "name").map(str::to_string)).collect())
}

/// The references of chart `part` (pasted from the workbook of `foreign`) to the sheets of that workbook this one does not have made links to it
/// (GitHub issue #367), as Excel pastes a chart of another workbook: an external link (`xl/externalLinks`) to its file with the cells the chart
/// shows as its cache, and the references `[n]Sheet!$A$1` (n its number among the links; one link per file). Without a file (never saved) or
/// for a sheet it does not have, the references become the values they showed (`chart_refs_to_values`). Run after the model's own links are
/// written, so that the numbers of those stay as their formulas have them.
pub(crate) fn link_chart_refs(package: &mut Package, workbook_part: &str, part: &str, foreign: &super::ForeignChart, has_sheet: &dyn Fn(&str) -> bool) -> Result<(), Error> {
    let sheets = foreign.path.as_ref().and_then(|_| workbook_sheet_names(&foreign.data)).unwrap_or_default();
    let linked = |name: &str| !has_sheet(name) && sheets.iter().any(|s| s.eq_ignore_ascii_case(name));
    let mut doc = package.xml(part)?;
    let Some(root) = doc.root_element() else { return Ok(()) };
    // The references to link, with the values their caches hold by cell.
    let mut cells: std::collections::BTreeMap<String, std::collections::BTreeMap<(u32, u32), ibis_doc_model::CellValue>> = std::collections::BTreeMap::new();
    let mut to_link: Vec<(NodeId, String, String)> = Vec::new();
    for r in doc.descendants(root).into_iter().filter(|&e| doc.is_element(e) && matches!(doc.local_name(e), "numRef" | "strRef")) {
        let Some(f) = doc.child(r, "f") else { continue };
        let formula = doc.text(f);
        let Some((sheet, range)) = formula.rsplit_once('!') else { continue };
        if sheet.starts_with('[') || sheet.starts_with("'[") {
            continue;
        }
        let name = sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).map_or_else(|| sheet.to_string(), |s| s.replace("''", "'"));
        if !linked(&name) {
            continue;
        }
        let name = sheets.iter().find(|s| s.eq_ignore_ascii_case(&name)).cloned().unwrap_or(name);
        // The cache's points in the order of the range's cells (a row or a column).
        if let Some(range) = crate::xlsx::parse_range(range) {
            let number = doc.local_name(r) == "numRef";
            let cache = doc.child(r, if number { "numCache" } else { "strCache" });
            let at: Vec<(u32, u32)> = (range.first_row..=range.last_row).flat_map(|row| (range.first_column..=range.last_column).map(move |col| (row, col))).collect();
            let book = cells.entry(name.clone()).or_default();
            let points: Vec<NodeId> = cache.map(|c| doc.elements(c).filter(|&e| doc.local_name(e) == "pt").collect()).unwrap_or_default();
            for pt in points {
                let (Some(idx), Some(v)) = (doc.attr(pt, "idx").and_then(|i| i.parse::<usize>().ok()), doc.child(pt, "v").map(|v| doc.text(v))) else { continue };
                let Some(&cell) = at.get(idx) else { continue };
                let value = match v.parse::<f64>() {
                    Ok(n) if number => ibis_doc_model::CellValue::Number(n),
                    _ => ibis_doc_model::CellValue::Text(v),
                };
                book.insert(cell, value);
            }
        }
        to_link.push((f, name, range.to_string()));
    }
    if !to_link.is_empty() {
        let path = foreign.path.as_deref().map(file_url).unwrap_or_default();
        let book = ibis_doc_model::ExternalBook {
            name: foreign.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            path: path.clone(),
            sheets: sheets.iter().map(|s| ibis_doc_model::ExternalSheet { name: s.clone(), cells: cells.remove(s).unwrap_or_default() }).collect(),
            broken: false,
        };
        let n = super::xlsx::link_number(package, workbook_part, &book)?;
        for (f, sheet, range) in to_link {
            let plain = super::pptx_chart_data::quote_sheet(&sheet) == sheet;
            let text = if plain { format!("[{n}]{sheet}!{range}") } else { format!("'[{n}]{}'!{range}", sheet.replace('\'', "''")) };
            doc.set_text(f, &text);
        }
        package.set_xml(part, doc);
    }
    // What is left (no file, or a sheet the workbook did not have): the values.
    chart_refs_to_values(package, part, has_sheet)
}

/// The references of chart `part` to the cells of a sheet `has_sheet` says no to made the values they showed (GitHub issue #367: a chart of
/// another workbook pasted in a workbook without its sheets; Excel stops at a reference to a sheet a workbook does not have): a `numRef` becomes
/// the `numLit` of its cache, a `strRef` the `strLit` of its cache, or, a series' name (`tx`), the `v` of its text, as Excel writes a chart
/// whose links are broken. A reference to another workbook (`[1]Sheet!…`) is kept.
pub(crate) fn chart_refs_to_values(package: &mut Package, part: &str, has_sheet: impl Fn(&str) -> bool) -> Result<(), Error> {
    let mut doc = package.xml(part)?;
    let Some(root) = doc.root_element() else { return Ok(()) };
    let refs: Vec<NodeId> = doc.descendants(root).into_iter().filter(|&e| doc.is_element(e) && matches!(doc.local_name(e), "numRef" | "strRef")).collect();
    let mut changed = false;
    for r in refs {
        let Some(f) = doc.child(r, "f") else { continue };
        let formula = doc.text(f);
        let Some((sheet, _)) = formula.rsplit_once('!') else { continue };
        if sheet.starts_with('[') {
            continue;
        }
        let sheet = sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')).map_or_else(|| sheet.to_string(), |s| s.replace("''", "'"));
        if has_sheet(&sheet) {
            continue;
        }
        changed = true;
        let prefix = doc.prefix(r).map(|p| format!("{p}:")).unwrap_or_default();
        let number = doc.local_name(r) == "numRef";
        let cache = doc.child(r, if number { "numCache" } else { "strCache" });
        let in_name = doc.parent(r).is_some_and(|p| doc.local_name(p) == "tx");
        if !number && in_name {
            let text = cache.and_then(|c| doc.elements(c).find(|&e| doc.local_name(e) == "pt")).and_then(|pt| doc.child(pt, "v")).map(|v| doc.text(v)).unwrap_or_default();
            let kids: Vec<NodeId> = doc.children(r).to_vec();
            for k in kids {
                doc.detach(k);
            }
            doc.rename(r, &format!("{prefix}v"));
            doc.set_text(r, &text);
            continue;
        }
        doc.detach(f);
        doc.rename(r, &format!("{prefix}{}", if number { "numLit" } else { "strLit" }));
        if let Some(cache) = cache {
            let kids: Vec<NodeId> = doc.children(cache).to_vec();
            let at = doc.children(r).iter().position(|&k| k == cache).unwrap_or(0);
            doc.detach(cache);
            for (i, k) in kids.into_iter().enumerate() {
                doc.detach(k);
                doc.insert(r, at + i, k);
            }
        }
    }
    if changed {
        package.set_xml(part, doc);
    }
    Ok(())
}

/// Remove customer data (`custDataLst`) elements whose `customXml` relationships are not copied.
fn strip_cust_data(doc: &mut XmlDocument) {
    let Some(root) = doc.root_element() else { return };
    let cust_nodes: Vec<NodeId> = doc
        .descendants(root)
        .into_iter()
        .filter(|&e| doc.is_element(e) && doc.name(e).split_once(':').map_or(doc.name(e), |(_, n)| n) == "custDataLst")
        .collect();
    for e in cust_nodes {
        doc.detach(e);
    }
}

/// Every relationship id (`r:id`, `r:embed`, `r:dm`, …) in `doc` renamed.
fn rename_ids(doc: &mut XmlDocument, renamed: &HashMap<String, String>) {
    let Some(root) = doc.root_element() else { return };
    for node in doc.descendants(root) {
        if !doc.is_element(node) {
            continue;
        }
        let changes: Vec<(String, String)> = doc
            .attributes(node)
            .iter()
            .filter(|a| a.name.split_once(':').is_some_and(|(p, _)| p != "xmlns" && doc.resolve_prefix(node, Some(p)) == Some(NS_R)))
            .filter_map(|a| renamed.get(&a.value).map(|n| (a.name.clone(), n.clone())))
            .collect();
        for (name, value) in changes {
            doc.set_attr(node, &name, &value);
        }
    }
}

const REL_SLIDE_MASTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";

/// The first related part of `kind` from `part` in `src`.
fn related(src: &Package, part: &str, kind: &str) -> Result<Option<String>, Error> {
    Ok(src.relationships(part)?.into_iter().find(|r| r.kind == kind && !r.external).and_then(|r| r.target_part(part)))
}

/// The ids of slide masters and layouts in use in `dest` (they share one
/// range, from 2 147 483 648).
pub(crate) fn used_master_ids(dest: &Package, presentation: &str) -> Result<u64, Error> {
    let mut max = 2_147_483_647u64;
    let mut look = |doc: &XmlDocument, list: &str| {
        if let Some(root) = doc.root_element()
            && let Some(l) = doc.child(root, list)
        {
            for e in doc.elements(l) {
                if let Some(v) = doc.attr(e, "id").and_then(|v| v.parse::<u64>().ok()) {
                    max = max.max(v);
                }
            }
        }
    };
    look(&dest.xml(presentation)?, "sldMasterIdLst");
    for rel in dest.relationships(presentation)?.into_iter().filter(|r| r.kind == REL_SLIDE_MASTER) {
        if let Some(master) = rel.target_part(presentation)
            && dest.contains(&master)
        {
            look(&dest.xml(&master)?, "sldLayoutIdLst");
        }
    }
    Ok(max)
}

/// The slide's master copied from `src` (its layouts and theme with it)
/// and added to the presentation's masters; returns the copied parts.
fn copy_master(src: &Package, master: &str, dest: &mut Package, presentation: &str, copies: &mut HashMap<String, String>) -> Result<(), Error> {
    let mut next = used_master_ids(dest, presentation)? + 1;
    let copied = copy_across(src, master, dest, copies)?;
    // Its layouts' ids, unique here.
    let mut doc = dest.xml(&copied)?;
    if let Some(root) = doc.root_element()
        && let Some(list) = doc.child(root, "sldLayoutIdLst")
    {
        let master_id = next;
        next += 1;
        for e in doc.elements(list).collect::<Vec<_>>() {
            doc.set_attr(e, "id", &next.to_string());
            next += 1;
        }
        dest.set_xml(&copied, doc);
        let rel = dest.add_relationship(presentation, REL_SLIDE_MASTER, &relative(presentation, &copied), false)?;
        let pdoc = dest.xml_mut(presentation)?;
        let proot = pdoc.root_element().ok_or_else(|| Error::new("プレゼンテーションが空です"))?;
        let list = pdoc.child(proot, "sldMasterIdLst").ok_or_else(|| crate::save::unsupported("マスターの一覧の無いプレゼンテーション"))?;
        let x = super::pptx_new::Prefixes::at(pdoc, list);
        let entry = x.import(pdoc, &format!("<{p}sldMasterId id=\"{master_id}\" {r}id=\"{rel}\"/>", p = x.p, r = x.r))?;
        let end = pdoc.children(list).len();
        pdoc.insert(list, end, entry);
    }
    Ok(())
}

/// Slide part `part` of `dest` (presentation part `presentation`) made from
/// `foreign`: following layout part `layout` of `dest`, or (keeping its
/// formatting) its own layout, copied with its master.
pub(crate) fn foreign_slide_part(dest: &mut Package, presentation: &str, layout: Option<&str>, part: &str, foreign: &ForeignSlide) -> Result<(), Error> {
    let src = Package::open(foreign.data.clone())?;
    let mut doc = src.xml(&foreign.part)?;
    let mut copies: HashMap<String, String> = HashMap::new();
    let layout = if foreign.keep_source {
        let src_layout = related(&src, &foreign.part, REL_SLIDE_LAYOUT)?.ok_or_else(|| crate::save::unsupported("レイアウトの無いスライドの貼り付け"))?;
        let src_master = related(&src, &src_layout, REL_SLIDE_MASTER)?.ok_or_else(|| crate::save::unsupported("マスターの無いレイアウトの貼り付け"))?;
        copy_master(&src, &src_master, dest, presentation, &mut copies)?;
        copies.get(&src_layout).cloned().ok_or_else(|| crate::save::unsupported("マスターに無いレイアウトの貼り付け"))?
    } else {
        layout.ok_or_else(|| Error::new("貼り付け先のレイアウトがありません"))?.to_string()
    };
    let mut renamed: HashMap<String, String> = HashMap::new();
    // The part first (empty), for its relationships.
    dest.set_xml(part, XmlDocument::parse(b"<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>").map_err(|e| Error::new(format!("スライドを貼り付けられません: {e}")))?);
    for rel in src.relationships(&foreign.part)? {
        if left_behind(&rel.kind) {
            continue;
        }
        let new_id = if rel.external {
            dest.add_relationship(part, &rel.kind, &rel.target, true)?
        } else {
            let Some(target) = rel.target_part(&foreign.part) else { continue };
            if !src.contains(&target) {
                continue;
            }
            let copied = copy_across(&src, &target, dest, &mut copies)?;
            dest.add_relationship(part, &rel.kind, &relative(part, &copied), false)?
        };
        renamed.insert(rel.id.clone(), new_id);
    }
    dest.add_relationship(part, REL_SLIDE_LAYOUT, &relative(part, &layout), false)?;
    rename_ids(&mut doc, &renamed);
    strip_cust_data(&mut doc);
    // The threaded comments' reference goes with them.
    if let Some(root) = doc.root_element()
        && let Some(list) = doc.child(root, "extLst")
    {
        let gone: Vec<NodeId> = doc.elements(list).filter(|&e| doc.attr(e, "uri") == Some(EXT_COMMENTS)).collect();
        for e in gone {
            doc.detach(e);
        }
        if doc.elements(list).next().is_none() {
            doc.detach(list);
        }
    }
    dest.set_xml(part, doc);
    Ok(())
}
