// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Saving shapes added to or removed from a sheet: a text box, a shape, a
//! line or a picture added gets an anchor (`xdr:twoCellAnchor`, a picture's
//! `oneCell`) in the sheet's drawing, which is made when the sheet has none;
//! one removed (or a chart) loses its anchor.

use std::collections::{HashMap, HashSet};

use ibis_doc_model::{MediaFormat, MediaId, Presentation, Shape, ShapeId, ShapeKind};
use ibis_ooxml::{NodeId, Package};

use super::{SourceMap, create_drawing, sheet_of, unsupported};
use crate::Error;
use super::super::pptx_new::{Prefixes, escape, shape_xml};

const REL_DRAWING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const ANCHORS: [&str; 3] = ["twoCellAnchor", "oneCellAnchor", "absoluteAnchor"];

/// What `write_shape_edits` did.
#[derive(Default)]
pub(super) struct ShapeEdits {
    /// The shapes added and removed.
    pub handled: HashSet<ShapeId>,
    /// The drawing part and the `cNvPr` id of each shape added to a drawing.
    pub added: HashMap<ShapeId, (String, String)>,
}

fn addable(shape: &Shape) -> bool {
    matches!(shape.kind, ShapeKind::TextBox(_) | ShapeKind::Auto(_) | ShapeKind::Line(_) | ShapeKind::Picture(_))
}

/// The ids of the shapes added and removed (their changes are written here,
/// not compared with the file's); charts moved to another sheet (`moved`)
/// are written apart.
pub(super) fn write_shape_edits(package: &mut Package, map: &SourceMap, baseline: &Presentation, current: &Presentation, moved: &HashSet<ShapeId>, new_charts: &HashMap<ShapeId, super::super::NewChartEntry>, chart_data: &super::super::pptx_chart_data::ChartDataEdits) -> Result<ShapeEdits, Error> {
    let mut handled = HashSet::new();
    let mut added_ids = HashMap::new();
    let Some(workbook) = current.workbook.as_deref() else { return Ok(ShapeEdits::default()) };
    let mut media: HashMap<MediaId, String> = HashMap::new();
    // The shapes added on every sheet first, then those removed: a chart cut and pasted (on this sheet or another) is a copy of
    // the part of the chart removed (`add_shape`), which is still there to copy.
    let mut removals: Vec<Shape> = Vec::new();
    for new_slide in &current.slides {
        let Some(new_sheet) = sheet_of(new_slide) else { continue };
        let Some(old_slide) = baseline.slide(new_slide.id) else { continue };
        let is_floating = |s: &Shape| !matches!(s.kind, ShapeKind::Sheet(_)) && !moved.contains(&s.id);
        let added: Vec<&Shape> = new_slide.shapes.iter().filter(|s| is_floating(s) && !old_slide.shapes.iter().any(|o| o.id == s.id)).collect();
        let removed: Vec<&Shape> = old_slide.shapes.iter().filter(|s| is_floating(s) && !new_slide.shapes.iter().any(|n| n.id == s.id)).collect();
        let groups_changed = old_slide.groups != new_slide.groups;
        if added.is_empty() && removed.is_empty() && !groups_changed {
            continue;
        }
        let index = workbook.sheets.iter().position(|s| s.slide == Some(new_slide.id)).ok_or_else(|| unsupported("このシートの変更"))?;
        let sheet_part = map.sheet_parts.get(index).cloned().flatten().ok_or_else(|| unsupported("このシートの変更"))?;
        // The anchor each shape added got (the drawing's last element after it is added), for the groups among them.
        let mut anchors: HashMap<ShapeId, NodeId> = HashMap::new();
        let mut sheet_drawing: Option<String> = None;
        for shape in &added {
            if let ShapeKind::Slicer(slicer) = &shape.kind {
                // A slicer's parts: its anchor, its entry and its cache.
                super::slicers::add_slicer(package, map, &sheet_part, new_sheet, shape, slicer, current)?;
                handled.insert(shape.id);
                continue;
            }
            if let ShapeKind::Timeline(timeline) = &shape.kind {
                super::slicers::add_timeline(package, map, &sheet_part, new_sheet, shape, timeline, current)?;
                handled.insert(shape.id);
                continue;
            }
            if let ShapeKind::Control(control) = &shape.kind {
                super::add_control(package, &sheet_part, new_sheet, shape, control)?;
                handled.insert(shape.id);
                continue;
            }
            if !addable(shape) && !matches!(shape.kind, ShapeKind::Chart(_)) {
                return Err(unsupported("この種類の図形（グラフなど）の追加"));
            }
            let drawing = match package.relationships(&sheet_part)?.into_iter().find(|r| r.kind == REL_DRAWING && !r.external) {
                Some(rel) => rel.target_part(&sheet_part).ok_or_else(|| unsupported("シートの描画パート"))?,
                None => create_drawing(package, &sheet_part)?,
            };
            let formula = new_slide.shape_formulas.get(&shape.id).map(String::as_str);
            let placement = new_slide.shape_placements.get(&shape.id).copied().unwrap_or(if matches!(shape.kind, ShapeKind::Picture(_)) {
                ibis_doc_model::ObjectPlacement::MoveOnly
            } else {
                ibis_doc_model::ObjectPlacement::MoveAndSize
            });
            let anchor = new_slide.shape_anchors.get(&shape.id).copied();
            add_shape(package, map, baseline, &drawing, new_sheet, shape, current, &mut media, new_charts, chart_data, formula, placement, anchor, new_slide.shape_names.get(&shape.id).map(String::as_str))?;
            handled.insert(shape.id);
            let doc = package.xml_mut(&drawing)?;
            if let Some(root) = doc.root_element()
                && let Some(&last) = doc.children(root).last()
            {
                anchors.insert(shape.id, last);
                if let Some(id) = doc.descendants(last).into_iter().find(|&n| doc.local_name(n) == "cNvPr").and_then(|n| doc.attr(n, "id")) {
                    added_ids.insert(shape.id, (drawing.clone(), id.to_string()));
                }
            }
            sheet_drawing = Some(drawing);
        }
        if groups_changed {
            write_group_changes(package, map, new_sheet, old_slide, new_slide, &mut anchors, sheet_drawing)?;
        }
        removals.extend(removed.into_iter().cloned());
    }
    for shape in &removals {
        match &shape.kind {
            // Slicers, timelines, and form controls are removed with their parts, apart.
            ShapeKind::Slicer(_) | ShapeKind::Timeline(_) | ShapeKind::Control(_) => {}
            ShapeKind::Chart(_) => {
                let source = map.charts.iter().find(|s| s.shape == shape.id).ok_or_else(|| unsupported("このグラフの削除"))?;
                remove_anchor(package, &source.drawing, source.frame_id.as_deref().unwrap_or(""), "graphicFrame")?;
                remove_chart_parts(package, &source.drawing, &source.chart)?;
                handled.insert(shape.id);
            }
            _ => {
                let source = map.shapes.iter().find(|s| s.shape == shape.id).ok_or_else(|| unsupported("この図形の削除"))?;
                remove_anchor(package, &source.drawing, &source.c_nv_pr_id, "")?;
                handled.insert(shape.id);
            }
        }
    }
    Ok(ShapeEdits { handled, added: added_ids })
}

/// The order the shapes of the sheet lie in (前面へ移動, 背面へ移動), where it changed: the drawing's anchors, and the shapes in a group, put in it.
/// `added`: where the shapes added by this save are.
pub(super) fn write_shape_order(package: &mut Package, map: &SourceMap, added: &HashMap<ShapeId, (String, String)>, old_slide: &ibis_doc_model::Slide, new_slide: &ibis_doc_model::Slide) -> Result<(), Error> {
    let ids = |s: &ibis_doc_model::Slide| s.shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Sheet(_))).map(|s| s.id).collect::<Vec<_>>();
    let (old, new) = (ids(old_slide), ids(new_slide));
    let (is_old, is_new): (HashSet<ShapeId>, HashSet<ShapeId>) = (old.iter().copied().collect(), new.iter().copied().collect());
    // As it is in the drawing now: those of the file as they were, then those added.
    let now: Vec<ShapeId> = old.iter().copied().filter(|id| is_new.contains(id)).chain(new.iter().copied().filter(|id| !is_old.contains(id))).collect();
    if now == new {
        return Ok(());
    }
    let not_yet = || unsupported("シートの図形の重なり順の変更");
    let place = |id: &ShapeId| {
        let of_shape = || map.shapes.iter().find(|s| s.shape == *id).map(|s| (s.drawing.clone(), s.c_nv_pr_id.clone()));
        let of_chart = || map.charts.iter().find(|c| c.shape == *id).and_then(|c| Some((c.drawing.clone(), c.frame_id.clone()?)));
        added.get(id).cloned().or_else(of_shape).or_else(of_chart)
    };
    let places: Vec<(String, String)> = new.iter().map(place).collect::<Option<_>>().ok_or_else(not_yet)?;
    let Some((drawing, _)) = places.first().cloned() else { return Ok(()) };
    if places.iter().any(|(d, _)| *d != drawing) {
        return Err(not_yet());
    }
    let doc = package.xml_mut(&drawing)?;
    let root = doc.root_element().ok_or_else(|| Error::new("描画の XML が空です"))?;
    let elements: HashMap<String, NodeId> = doc.descendants(root).into_iter().filter(|&n| doc.local_name(n) == "cNvPr").filter_map(|n| Some((doc.attr(n, "id")?.to_string(), super::element_of(doc, n)?))).collect();
    let wanted: Vec<NodeId> = places.iter().map(|(_, id)| elements.get(id).copied()).collect::<Option<_>>().ok_or_else(not_yet)?;
    // Each element from a shape up to its anchor, by the first of its shapes.
    let mut rank: HashMap<NodeId, usize> = HashMap::new();
    let mut holders: Vec<NodeId> = Vec::new();
    for (i, &node) in wanted.iter().enumerate() {
        let mut at = node;
        while at != root && !rank.contains_key(&at) {
            rank.insert(at, i);
            let Some(parent) = doc.parent(at) else { break };
            if !holders.contains(&parent) {
                holders.push(parent);
            }
            at = parent;
        }
    }
    for holder in holders {
        let children = doc.children(holder).to_vec();
        let mut ranked: Vec<NodeId> = children.iter().copied().filter(|c| rank.contains_key(c)).collect();
        let before = ranked.clone();
        ranked.sort_by_key(|c| rank[c]);
        if ranked == before {
            continue;
        }
        for &c in &before {
            doc.detach(c);
        }
        let mut next = ranked.into_iter();
        for (at, c) in children.iter().enumerate() {
            if rank.contains_key(c)
                && let Some(node) = next.next()
            {
                doc.insert(holder, at, node);
            }
        }
    }
    // A shape between those of a group cannot be said.
    let at: HashMap<NodeId, usize> = doc.descendants(root).into_iter().enumerate().map(|(i, n)| (n, i)).collect();
    if wanted.windows(2).any(|w| at.get(&w[0]) > at.get(&w[1])) {
        return Err(not_yet());
    }
    Ok(())
}

// limit-ok: a group's nest is kept within MAX_PARSE_DEPTH by every reader and by `Slide::valid_groups`
fn group_leaves(group: &ibis_doc_model::ShapeGroup, out: &mut Vec<ShapeId>) {
    for child in &group.children {
        match child {
            ibis_doc_model::GroupMember::Shape(id) => out.push(*id),
            ibis_doc_model::GroupMember::Group(inner) => group_leaves(inner, out),
        }
    }
}

/// `group`'s shapes, each in the anchor `anchors` gives, moved into one anchor of the group's frame (`xdr:twoCellAnchor` with an `xdr:grpSp`, a group in it an
/// `xdr:grpSp` of its own); their anchors are removed. A group's children's space is its own (`chOff`, `chExt` = `off`, `ext`): the shapes keep the frames they were written with.
fn group_anchors(package: &mut Package, drawing: &str, sheet: &ibis_doc_model::Sheet, slide: &ibis_doc_model::Slide, group: &ibis_doc_model::ShapeGroup, anchors: &HashMap<ShapeId, NodeId>) -> Result<(), Error> {
    let doc = package.xml_mut(drawing)?;
    let root = doc.root_element().ok_or_else(|| Error::new("描画の XML が空です"))?;
    let mut next_id = 1 + doc.descendants(root).into_iter().filter(|&n| doc.local_name(n) == "cNvPr").filter_map(|n| doc.attr(n, "id")?.parse::<u32>().ok()).max().unwrap_or(0);
    let x = Prefixes::drawing(doc, root);
    let (xdr, a) = (x.p.clone(), x.a.clone());
    let frame_of = |g: &ibis_doc_model::ShapeGroup| {
        let mut ids = Vec::new();
        group_leaves(g, &mut ids);
        let frames: Vec<_> = ids.iter().filter_map(|id| slide.shape(*id)).map(|s| s.frame).collect();
        let x0 = frames.iter().map(|f| f.x).min().unwrap_or(0);
        let y0 = frames.iter().map(|f| f.y).min().unwrap_or(0);
        let x1 = frames.iter().map(|f| f.x + f.width).max().unwrap_or(0);
        let y1 = frames.iter().map(|f| f.y + f.height).max().unwrap_or(0);
        (x0, y0, x1, y1)
    };
    let group_xml = |g: &ibis_doc_model::ShapeGroup, id: u32| {
        let (x0, y0, x1, y1) = frame_of(g);
        let (w, h) = (x1 - x0, y1 - y0);
        format!(
            "<{xdr}grpSp><{xdr}nvGrpSpPr><{xdr}cNvPr id=\"{id}\" name=\"{}\"/><{xdr}cNvGrpSpPr/></{xdr}nvGrpSpPr><{xdr}grpSpPr><{a}xfrm><{a}off x=\"{x0}\" y=\"{y0}\"/><{a}ext cx=\"{w}\" cy=\"{h}\"/><{a}chOff x=\"{x0}\" y=\"{y0}\"/><{a}chExt cx=\"{w}\" cy=\"{h}\"/></{a}xfrm></{xdr}grpSpPr></{xdr}grpSp>",
            escape(if g.name.is_empty() { "Group" } else { &g.name })
        )
    };
    let (x0, y0, x1, y1) = frame_of(group);
    let ((c0, co0), (r0, ro0)) = sheet.locate_emu(x0, y0);
    let ((c1, co1), (r1, ro1)) = sheet.locate_emu(x1, y1);
    let corner = |name: &str, c: u32, co: i64, r: u32, ro: i64| format!("<{xdr}{name}><{xdr}col>{c}</{xdr}col><{xdr}colOff>{co}</{xdr}colOff><{xdr}row>{r}</{xdr}row><{xdr}rowOff>{ro}</{xdr}rowOff></{xdr}{name}>");
    let outer = group_xml(group, next_id);
    next_id += 1;
    let anchor_xml = format!("<{xdr}twoCellAnchor>{}{}{outer}<{xdr}clientData/></{xdr}twoCellAnchor>", corner("from", c0, co0, r0, ro0), corner("to", c1, co1, r1, ro1));
    let anchor = x.import(doc, &anchor_xml)?;
    let grp = doc.children(anchor).iter().copied().find(|&n| doc.local_name(n) == "grpSp").ok_or_else(|| Error::new("グループの XML"))?;
    // limit-ok: a group's nest is kept within MAX_PARSE_DEPTH by `valid_groups`
    fn fill(doc: &mut ibis_ooxml::XmlDocument, x: &Prefixes, grp: NodeId, g: &ibis_doc_model::ShapeGroup, anchors: &HashMap<ShapeId, NodeId>, next_id: &mut u32, group_xml: &dyn Fn(&ibis_doc_model::ShapeGroup, u32) -> String) -> Result<(), Error> {
        for child in &g.children {
            match child {
                ibis_doc_model::GroupMember::Shape(id) => {
                    let Some(&old) = anchors.get(id) else { continue };
                    let element = doc.children(old).iter().copied().find(|&n| !matches!(doc.local_name(n), "from" | "to" | "ext" | "pos" | "clientData"));
                    if let Some(element) = element {
                        doc.detach(element);
                        let count = doc.children(grp).len();
                        doc.insert(grp, count, element);
                    }
                    doc.detach(old);
                }
                ibis_doc_model::GroupMember::Group(inner) => {
                    let node = x.import(doc, &group_xml(inner, *next_id))?;
                    *next_id += 1;
                    let count = doc.children(grp).len();
                    doc.insert(grp, count, node);
                    fill(doc, x, node, inner, anchors, next_id, group_xml)?;
                }
            }
        }
        Ok(())
    }
    // The group goes where the first of its shapes was (in the drawing's order, which is the order the shapes are drawn in).
    let mut ids = Vec::new();
    group_leaves(group, &mut ids);
    let at = ids.iter().filter_map(|id| anchors.get(id)).filter_map(|&a| doc.children(root).iter().position(|&n| n == a)).min();
    fill(doc, &x, grp, group, anchors, &mut next_id, &group_xml)?;
    let count = doc.children(root).len();
    doc.insert(root, at.unwrap_or(count).min(count), anchor);
    Ok(())
}

/// The groups of a sheet changed (made, undone, made again of other shapes; K0142, #367): the shapes of the groups that went or came, each read from the file
/// (`map.shapes`) or added by this save (`anchors`), get an anchor of their own where they are (`own_anchor`; the anchors of the groups that went are left empty
/// and removed), and each group made is one anchor with its shapes in an `xdr:grpSp` (`group_anchors`; a slide's group pasted, GitHub issue #367 W4a: Excel keeps
/// it a group). A group that went keeps nothing of its own (its `grpSpPr`: the reader keeps none of it either).
fn write_group_changes(package: &mut Package, map: &SourceMap, sheet: &ibis_doc_model::Sheet, old_slide: &ibis_doc_model::Slide, new_slide: &ibis_doc_model::Slide, anchors: &mut HashMap<ShapeId, NodeId>, mut drawing: Option<String>) -> Result<(), Error> {
    let gone: Vec<&ibis_doc_model::ShapeGroup> = old_slide.groups.iter().filter(|g| !new_slide.groups.contains(g)).collect();
    let made: Vec<&ibis_doc_model::ShapeGroup> = new_slide.groups.iter().filter(|g| !old_slide.groups.contains(g)).collect();
    let mut leaves = Vec::new();
    for group in gone.iter().chain(&made) {
        group_leaves(group, &mut leaves);
    }
    for id in leaves {
        if anchors.contains_key(&id) {
            continue;
        }
        let Some(shape) = new_slide.shape(id) else { continue };
        let source = map.shapes.iter().find(|s| s.shape == id).ok_or_else(|| unsupported("グループの図形の位置"))?;
        let placement = new_slide.shape_placements.get(&id).copied().unwrap_or(ibis_doc_model::ObjectPlacement::MoveAndSize);
        let anchor = own_anchor(package, &source.drawing, &source.c_nv_pr_id, sheet, shape, placement, new_slide.shape_anchors.get(&id).copied())?;
        anchors.insert(id, anchor);
        drawing.get_or_insert_with(|| source.drawing.clone());
    }
    let Some(drawing) = drawing else { return Ok(()) };
    for group in made {
        let mut ids = Vec::new();
        group_leaves(group, &mut ids);
        if !ids.is_empty() && ids.iter().all(|id| anchors.contains_key(id)) {
            group_anchors(package, &drawing, sheet, new_slide, group, anchors)?;
        }
    }
    Ok(())
}

/// The anchor of its own the shape whose `cNvPr` id is `id` has: the one it is in where it is the anchor's shape, else a new `xdr:twoCellAnchor` of its frame (by
/// `placement`'s `editAs`) put before the anchor of its group, with the shape's element moved into it and its `a:xfrm` set to the frame (out of the group's child space);
/// the group's anchor is removed when no shape is left in it.
fn own_anchor(package: &mut Package, drawing: &str, id: &str, sheet: &ibis_doc_model::Sheet, shape: &Shape, placement: ibis_doc_model::ObjectPlacement, preserved_anchor: Option<ibis_doc_model::SheetAnchor>) -> Result<NodeId, Error> {
    const SHAPES: [&str; 5] = ["sp", "cxnSp", "pic", "graphicFrame", "grpSp"];
    let doc = package.xml_mut(drawing)?;
    let root = doc.root_element().ok_or_else(|| Error::new("描画の XML が空です"))?;
    let element = doc
        .descendants(root)
        .into_iter()
        .filter(|&n| doc.local_name(n) == "cNvPr" && doc.attr(n, "id") == Some(id))
        .filter_map(|n| doc.parent(n).and_then(|nv| doc.parent(nv)))
        .find(|&e| SHAPES.contains(&doc.local_name(e)))
        .ok_or_else(|| unsupported("グループの図形の位置"))?;
    let mut top = doc.parent(element);
    while let Some(n) = top {
        if ANCHORS.contains(&doc.local_name(n)) {
            break;
        }
        top = doc.parent(n);
    }
    let top = top.ok_or_else(|| unsupported("グループの図形の位置"))?;
    if doc.parent(element) == Some(top) {
        return Ok(top);
    }
    let x = Prefixes::drawing(doc, root);
    let xdr = x.p.clone();
    let f = shape.frame;
    // Prefer preserved non-destructive cell anchor when available so saving while collapsed keeps `<xdr:from>`/`<xdr:to>` (#439 D1).
    let (from_pt, to_pt) = ibis_doc_model::sheet_anchor::two_cell_corners_for_save(sheet, preserved_anchor, f, shape.rotation);
    let corner = |name: &str, p: ibis_doc_model::CellAnchorPoint| format!("<{xdr}{name}><{xdr}col>{}</{xdr}col><{xdr}colOff>{}</{xdr}colOff><{xdr}row>{}</{xdr}row><{xdr}rowOff>{}</{xdr}rowOff></{xdr}{name}>", p.col, p.col_off, p.row, p.row_off);
    let edit_as = match placement {
        ibis_doc_model::ObjectPlacement::MoveOnly => " editAs=\"oneCell\"",
        ibis_doc_model::ObjectPlacement::Free => " editAs=\"absolute\"",
        _ => "",
    };
    let anchor = x.import(doc, &format!("<{xdr}twoCellAnchor{edit_as}>{}{}<{xdr}clientData/></{xdr}twoCellAnchor>", corner("from", from_pt), corner("to", to_pt)))?;
    doc.detach(element);
    doc.insert(anchor, 2, element);
    let xfrm = doc
        .elements(element)
        .find(|&n| matches!(doc.local_name(n), "spPr" | "grpSpPr"))
        .and_then(|pr| doc.elements(pr).find(|&n| doc.local_name(n) == "xfrm"))
        .or_else(|| doc.elements(element).find(|&n| doc.local_name(n) == "xfrm"));
    if let Some(xfrm) = xfrm {
        let off = doc.elements(xfrm).find(|&n| doc.local_name(n) == "off");
        let ext = doc.elements(xfrm).find(|&n| doc.local_name(n) == "ext");
        if let Some(off) = off {
            doc.set_attr(off, "x", &f.x.to_string());
            doc.set_attr(off, "y", &f.y.to_string());
        }
        if let Some(ext) = ext {
            doc.set_attr(ext, "cx", &f.width.to_string());
            doc.set_attr(ext, "cy", &f.height.to_string());
        }
    }
    doc.insert_before(top, anchor);
    let left = doc.descendants(top).into_iter().any(|n| matches!(doc.local_name(n), "sp" | "cxnSp" | "pic" | "graphicFrame"));
    if !left {
        doc.detach(top);
    }
    Ok(anchor)
}

/// The anchor holding the element with `cNvPr` id `id` (of local name
/// `kind` if given) detached.
fn remove_anchor(package: &mut Package, drawing: &str, id: &str, kind: &str) -> Result<(), Error> {
    let doc = package.xml_mut(drawing)?;
    let root = doc.root_element().ok_or_else(|| Error::new("描画の XML が空です"))?;
    let c_nv_pr = doc.descendants(root).into_iter().find(|&n| doc.local_name(n) == "cNvPr" && doc.attr(n, "id") == Some(id) && (kind.is_empty() || doc.parent(n).and_then(|p| doc.parent(p)).is_some_and(|f| doc.local_name(f) == kind)));
    let mut at = c_nv_pr;
    while let Some(n) = at {
        if ANCHORS.contains(&doc.local_name(n)) {
            doc.detach(n);
            return Ok(());
        }
        at = doc.parent(n);
    }
    Err(unsupported("削除する図形の位置"))
}

/// A removed chart's part, and the parts only it related to (its workbook,
/// style and colors), gone, with the drawing's relationship to it.
fn remove_chart_parts(package: &mut Package, drawing: &str, chart: &str) -> Result<(), Error> {
    let others = package.names().filter(|n| *n != drawing && n.ends_with(".rels")).map(str::to_string).collect::<Vec<_>>();
    let used_elsewhere = |package: &Package, part: &str, except: &str| -> bool {
        others.iter().filter(|r| r.as_str() != except).any(|rels| {
            let source = rels.replace("_rels/", "").trim_end_matches(".rels").to_string();
            package.relationships(&source).map(|v| v.iter().any(|r| r.target_part(&source).as_deref() == Some(part))).unwrap_or(false)
        })
    };
    let chart_rels = ibis_ooxml::package::relationships_part(chart);
    if used_elsewhere(package, chart, &ibis_ooxml::package::relationships_part(drawing)) {
        return Ok(());
    }
    for rel in package.relationships(drawing)?.into_iter().filter(|r| !r.external && r.target_part(drawing).as_deref() == Some(chart)) {
        package.remove_relationship(drawing, &rel.id)?;
    }
    for rel in package.relationships(chart)?.into_iter().filter(|r| !r.external) {
        if let Some(part) = rel.target_part(chart)
            && !used_elsewhere(package, &part, &chart_rels)
        {
            package.remove_override(&part)?;
            package.remove(&part);
        }
    }
    package.remove(&chart_rels);
    package.remove_override(chart)?;
    package.remove(chart);
    Ok(())
}

ibis_tls::thread_local! {
    /// The charts of other workbooks this save put in (their parts), whose references are linked once the model's links are written.
    static FOREIGN_LINKS: std::cell::RefCell<Vec<(String, super::super::ForeignChart)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Forgets the charts of other workbooks noted by a save that did not end.
pub(super) fn begin_foreign_links() {
    FOREIGN_LINKS.with(|l| l.borrow_mut().clear());
}

/// The references of the charts of other workbooks this save put in: to their files (`link_chart_refs`), after the model's own links.
pub(super) fn link_foreign_charts(package: &mut Package, workbook_part: &str, current: &ibis_doc_model::Presentation) -> Result<(), Error> {
    let charts = FOREIGN_LINKS.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let has_sheet = |name: &str| current.slides.iter().any(|s| s.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)));
    for (part, foreign) in charts {
        super::super::pptx_foreign::link_chart_refs(package, workbook_part, &part, &foreign, &has_sheet)?;
    }
    Ok(())
}

fn add_shape(package: &mut Package, map: &SourceMap, baseline: &Presentation, drawing: &str, sheet: &ibis_doc_model::Sheet, shape: &Shape, current: &Presentation, media: &mut HashMap<MediaId, String>, new_charts: &HashMap<ShapeId, super::super::NewChartEntry>, chart_data: &super::super::pptx_chart_data::ChartDataEdits, formula: Option<&str>, placement: ibis_doc_model::ObjectPlacement, preserved_anchor: Option<ibis_doc_model::SheetAnchor>, name: Option<&str>) -> Result<(), Error> {
    // The relationship of a picture's image, or of a chart's part.
    let rel = match &shape.kind {
        ShapeKind::Chart(after) => {
            if let Some(foreign) = new_charts.get(&shape.id).and_then(|e| e.foreign.as_ref()) {
                // A chart of another file (GitHub issue #367): its part copied from there, with the changes made to the copy since.
                let part = super::super::pptx_foreign::foreign_chart_part(package, foreign, "xl")?;
                // Its references to sheets this workbook does not have: links to the file it came from, or the values they showed (after the
                // model's own links are written: `link_foreign_charts`).
                FOREIGN_LINKS.with(|l| l.borrow_mut().push((part.clone(), foreign.clone())));
                if foreign.chart != **after {
                    super::write_chart_change(package, current, &part, &foreign.chart, after, super::chart_edit(chart_data, shape.id, after))?;
                }
                Some(package.add_relationship(drawing, super::super::pptx_new_chart::REL_CHART, &super::super::pptx::relative(drawing, &part), false)?)
            } else if let Some(original) = new_charts.get(&shape.id).and_then(|e| e.copy_of) {
                // A copy of a chart of the file: its part (and what only it relates to) copied, with the changes made to the copy since.
                let source = map.charts.iter().find(|c| c.shape == original).ok_or_else(|| unsupported("グラフの複製・貼り付け"))?;
                let kind = package.relationships(&source.drawing)?.into_iter().find(|r| !r.external && r.target_part(&source.drawing).as_deref() == Some(source.chart.as_str())).map(|r| r.kind).ok_or_else(|| unsupported("グラフの複製・貼り付け"))?;
                let part = super::super::pptx::copy_owned_part(package, &source.chart)?;
                let old = baseline.slides.iter().flat_map(|s| &s.shapes).find_map(|s| match &s.kind {
                    ShapeKind::Chart(c) if s.id == original => Some(c.clone()),
                    _ => None,
                });
                if let Some(old) = old
                    && *old != **after
                {
                    super::write_chart_change(package, current, &part, &old, after, super::chart_edit(chart_data, shape.id, after))?;
                }
                Some(package.add_relationship(drawing, &kind, &super::super::pptx::relative(drawing, &part), false)?)
            } else if let Some(entry) = new_charts.get(&shape.id) {
                if entry.kind.is_chart_ex() {
                    // A new kind (waterfall, histogram, Pareto, funnel): it reads the cells its references name.
                    // (Those of the time it was put in, which may be gone since: its source, written over it below, has what it reads now.)
                    let own = || (entry.template.is_some() && after.ex_source.is_some()).then(|| ex_cells(current, &[], entry.kind)).flatten();
                    let cells = ex_cells(current, &entry.refs, entry.kind).or_else(own).ok_or_else(|| unsupported("このグラフのデータ"))?;
                    let (rel, part) = super::super::pptx_new_chart::add_sheet_chart_ex_part(package, drawing, entry.kind, &cells)?;
                    if let Some(template) = &entry.template {
                        // (Not only where the two differ: what the source reads does not count in that.)
                        super::write_chart_ex(package, &part, template, after)?;
                        super::super::pptx_chart_ex::refill(package, &part, current)?;
                    }
                    return add_anchor(package, drawing, sheet, shape, Some(rel), true, formula, placement, preserved_anchor, name);
                }
                let (rel, part) = super::super::pptx_new_chart::add_sheet_chart_part(package, drawing, entry.kind, entry.refs.is_empty())?;
                if let Some(template) = &entry.template {
                    // Its series from the cells, then the rest of what was set since.
                    // They are those the chart reads now: rows put in, a sheet renamed or cells moved since it was put in have moved them (K0384).
                    let refs = if after.cell_refs.is_empty() {
                        super::chart_edit(chart_data, shape.id, after).map_or_else(|| entry.refs.clone(), |d| d.series.clone())
                    } else {
                        super::super::pptx_chart_data::refs_of(after)
                    };
                    let template_series: usize = template.groups.iter().map(|g| g.series.len()).sum();
                    let after_series: usize = after.groups.iter().map(|g| g.series.len()).sum();
                    let wrote_series = !refs.is_empty() || template_series != after_series;
                    if wrote_series {
                        super::super::pptx_chart_data::write_sheet_chart_series(package, current, &part, Some(template), after, &refs)?;
                    }
                    let base_groups: Vec<_> = template
                        .groups
                        .iter()
                        .zip(&after.groups)
                        .map(|(t_g, a_g)| ibis_doc_model::ChartGroup {
                            kind: t_g.kind,
                            three_d: t_g.three_d,
                            grouping: t_g.grouping,
                            of_pie: t_g.of_pie.clone(),
                            axes: t_g.axes.clone(),
                            series: if wrote_series { a_g.series.clone() } else { t_g.series.clone() },
                        })
                        .collect();
                    let base = ibis_doc_model::Chart {
                        groups: if base_groups.len() == after.groups.len() { base_groups } else { template.groups.clone() },
                        ..template.clone()
                    };
                    if base != **after {
                        super::write_chart_settings(package, &part, &base, after)?;
                    }
                }
                Some(rel)
            } else if after.is_pivot_chart() {
                let (rel, part) = super::super::pptx_new_chart::add_sheet_chart_part(package, drawing, super::super::NewChartKind::ClusteredColumn, false)?;
                super::super::pptx_chart_data::write_pivot_chart_series(package, &part, after)?;
                let mut base = (**after).clone();
                base.style = None;
                base.pivot_source = None;
                base.title = None;
                base.legend = Some(ibis_doc_model::Legend {
                    side: ibis_doc_model::Side::Bottom,
                    source_position: Some(ibis_doc_model::LegendPosition::Bottom),
                    overlay: Some(false),
                    layout: None,
                    text: after.legend.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
                    hidden: Vec::new(),
                });
                for g in &mut base.groups {
                    g.kind = ibis_doc_model::ChartType::Bar { horizontal: false, gap_width: 219, overlap: -27 };
                    g.grouping = ibis_doc_model::Grouping::Standard;
                    g.three_d = None;
                    for s in &mut g.series {
                        s.fill = ibis_doc_model::Fill::None;
                        s.stroke = None;
                        s.labels = None;
                        s.marker = None;
                        s.trendline = None;
                        s.error_bars = None;
                    }
                }
                if base != **after {
                    super::write_chart_settings(package, &part, &base, after)?;
                }
                Some(rel)
            } else {
                return Err(unsupported("グラフの複製・貼り付け"));
            }
        }
        ShapeKind::Picture(picture) => {
            let part = match media.get(&picture.media) {
                Some(p) => p.clone(),
                None => {
                    let part = write_image(package, current, picture.media)?;
                    media.insert(picture.media, part.clone());
                    part
                }
            };
            let target = super::super::pptx::relative(drawing, &part);
            Some(package.add_relationship(drawing, REL_IMAGE, &target, false)?)
        }
        _ => None,
    };
    add_anchor(package, drawing, sheet, shape, rel, false, formula, placement, preserved_anchor, name)
}

/// The cells a new chartEx chart reads: the first series' name, categories and values as the sheet holds them now.
fn ex_cells(current: &Presentation, refs: &[super::super::pptx_chart_data::SeriesRefs], kind: super::super::NewChartKind) -> Option<super::super::pptx_new_chart::ExCells> {
    use ibis_doc_model::CellValue;
    let Some(first) = refs.first() else {
        // Blank chartEx from an empty cell (K0236): match Excel 365's placeholder `<cx:f>_xlchart.v1.0</cx:f>` with zero cached points and no sheet cell reference.
        return Some(super::super::pptx_new_chart::ExCells {
            name: None,
            categories: None,
            values: ("_xlchart.v1.0".to_string(), Vec::new()),
            title: String::new(),
        });
    };
    let read = |reference: &str| -> Option<(String, Vec<CellValue>)> {
        let (sheet, range) = super::super::pptx_chart_data::parse_ref(reference)?;
        let model = super::super::pptx_chart_data::sheet_of(current, &sheet)?;
        let mut cells = Vec::new();
        for row in range.first_row..=range.last_row {
            for column in range.first_column..=range.last_column {
                cells.push(model.cell(row, column).map(|c| c.value.clone()).unwrap_or(CellValue::Empty));
            }
        }
        Some((reference.to_string(), cells))
    };
    let (values_ref, values) = read(first.values.as_deref()?)?;
    let text = |v: &CellValue| match v {
        CellValue::Text(t) => t.clone(),
        CellValue::Number(n) => ibis_calc::number_to_xml(*n),
        CellValue::Bool(b) => if *b { "TRUE".into() } else { "FALSE".into() },
        _ => String::new(),
    };
    let name = first.name.as_deref().and_then(read).map(|(r, v)| (r, v.first().map(text).unwrap_or_default()));
    let title = name.as_ref().map(|n| n.1.clone()).unwrap_or_default();
    // A histogram counts values only: no categories. A hierarchy (a treemap, a sunburst) has a column of
    // categories for each level, the finest level first.
    let categories = if kind == super::super::NewChartKind::Histogram {
        None
    } else {
        first.categories.as_deref().and_then(|reference| {
            let (sheet, range) = super::super::pptx_chart_data::parse_ref(reference)?;
            let model = super::super::pptx_chart_data::sheet_of(current, &sheet)?;
            let levels: Vec<Vec<String>> = (range.first_column..=range.last_column)
                .rev()
                .map(|column| (range.first_row..=range.last_row).map(|row| text(&model.cell(row, column).map(|c| c.value.clone()).unwrap_or(CellValue::Empty))).collect())
                .collect();
            Some((reference.to_string(), levels))
        })
    };
    Some(super::super::pptx_new_chart::ExCells {
        name,
        categories,
        values: (values_ref, values.iter().map(|v| if let CellValue::Number(n) = v { Some(*n) } else { None }).collect()),
        title,
    })
}

/// A new shape's anchor in the sheet's drawing, at its frame: a chart (`ex`: a chartEx one, in its alternate-content
/// wrapper) or a picture or another shape, with the relationship `rel` it shows.
fn add_anchor(package: &mut Package, drawing: &str, sheet: &ibis_doc_model::Sheet, shape: &Shape, rel: Option<String>, ex: bool, formula: Option<&str>, placement: ibis_doc_model::ObjectPlacement, preserved_anchor: Option<ibis_doc_model::SheetAnchor>, name: Option<&str>) -> Result<(), Error> {
    let frame = shape.frame;
    let doc = package.xml_mut(drawing)?;
    let root = doc.root_element().ok_or_else(|| Error::new("描画の XML が空です"))?;
    let id = 1 + doc.descendants(root).into_iter().filter(|&n| doc.local_name(n) == "cNvPr").filter_map(|n| doc.attr(n, "id")?.parse::<u32>().ok()).max().unwrap_or(0);
    let x = Prefixes::drawing(doc, root);
    let xdr = x.p.clone();
    let body = match &shape.kind {
        ShapeKind::Chart(_) if ex => super::super::pptx_new_chart::frame_ex_sheet_xml(&x.p, &x.a, &x.r, id, &crate::chart_name(id - 1), rel.as_deref().unwrap_or("")),
        ShapeKind::Chart(_) => super::super::pptx_new_chart::frame_xml(&x.p, &x.a, &x.r, id, &crate::chart_name(id - 1), frame, rel.as_deref().unwrap_or("")),
        _ => shape_xml(&x, shape, id, rel.as_deref())?,
    }
    .replace(&format!("<{xdr}nvPr/>"), "");
    let body = if let Some(f) = formula {
        if matches!(shape.kind, ShapeKind::Picture(_)) {
            let f_tag = format!("<{xdr}f>{}</{xdr}f></{xdr}pic>", escape(f));
            body.replace(&format!("</{xdr}pic>"), &f_tag)
        } else {
            let f_tag = format!("<{xdr}f>{}</{xdr}f></{xdr}sp>", escape(f));
            body.replace(&format!("</{xdr}sp>"), &f_tag)
        }
    } else {
        body
    };
    // Prefer preserved non-destructive cell anchor when available so saving while collapsed keeps `<xdr:from>`/`<xdr:to>` (#439 D1).
    let boxed = crate::sheet_anchor::anchor_box(frame, shape.rotation as i64);
    let (from_pt, to_pt) = ibis_doc_model::sheet_anchor::two_cell_corners_for_save(sheet, preserved_anchor, frame, shape.rotation);
    let corner = |name: &str, p: ibis_doc_model::CellAnchorPoint| format!("<{xdr}{name}><{xdr}col>{}</{xdr}col><{xdr}colOff>{}</{xdr}colOff><{xdr}row>{}</{xdr}row><{xdr}rowOff>{}</{xdr}rowOff></{xdr}{name}>", p.col, p.col_off, p.row, p.row_off);
    let anchor = match placement {
        ibis_doc_model::ObjectPlacement::MoveOnly if matches!(shape.kind, ShapeKind::Picture(_)) => {
            let (one_from, w, h) = match preserved_anchor {
                Some(ibis_doc_model::SheetAnchor::OneCell { from, width, height }) => (from, width, height),
                _ => (from_pt, boxed.width, boxed.height),
            };
            format!("<{xdr}oneCellAnchor>{}<{xdr}ext cx=\"{w}\" cy=\"{h}\"/>{body}<{xdr}clientData/></{xdr}oneCellAnchor>", corner("from", one_from))
        }
        ibis_doc_model::ObjectPlacement::MoveOnly => {
            format!("<{xdr}twoCellAnchor editAs=\"oneCell\">{}{}{body}<{xdr}clientData/></{xdr}twoCellAnchor>", corner("from", from_pt), corner("to", to_pt))
        }
        ibis_doc_model::ObjectPlacement::Free => {
            format!("<{xdr}twoCellAnchor editAs=\"absolute\">{}{}{body}<{xdr}clientData/></{xdr}twoCellAnchor>", corner("from", from_pt), corner("to", to_pt))
        }
        ibis_doc_model::ObjectPlacement::MoveAndSize => {
            format!("<{xdr}twoCellAnchor editAs=\"twoCell\">{}{}{body}<{xdr}clientData/></{xdr}twoCellAnchor>", corner("from", from_pt), corner("to", to_pt))
        }
    };
    let node: NodeId = x.import(doc, &anchor)?;
    // The shape's own name is kept (an ink stroke's `インク N` is what 「すべてのインクを消去」 finds again after the file is opened).
    if let Some(name) = name.filter(|n| !n.is_empty())
        && let Some(c_nv_pr) = doc.descendants(node).into_iter().find(|&n| doc.local_name(n) == "cNvPr")
    {
        doc.set_attr(c_nv_pr, "name", name);
    }
    let count = doc.children(root).len();
    doc.insert(root, count, node);
    Ok(())
}

/// A relationship of the drawing part `drawing` to the image of media `id`, written into the package.
pub(super) fn image_relationship(package: &mut Package, current: &Presentation, drawing: &str, id: MediaId) -> Result<String, Error> {
    let part = write_image(package, current, id)?;
    Ok(package.add_relationship(drawing, REL_IMAGE, &super::super::pptx::relative(drawing, &part), false)?)
}

/// The image of media `id` written as `xl/media/imageN.ext`.
fn write_image(package: &mut Package, current: &Presentation, id: MediaId) -> Result<String, Error> {
    let m = current.media(id).ok_or_else(|| Error::new("画像のデータがありません"))?;
    let (ext, content_type) = match m.format {
        MediaFormat::Png => ("png", "image/png"),
        MediaFormat::Jpeg => ("jpeg", "image/jpeg"),
        MediaFormat::Gif => ("gif", "image/gif"),
        MediaFormat::Bmp => ("bmp", "image/bmp"),
        MediaFormat::Tiff => ("tiff", "image/tiff"),
        MediaFormat::Emf => ("emf", "image/x-emf"),
        MediaFormat::Wmf => ("wmf", "image/x-wmf"),
        MediaFormat::Svg => ("svg", "image/svg+xml"),
        _ => return Err(unsupported("この形式の画像の追加")),
    };
    let part = super::super::pptx::next_part_name(package, &format!("xl/media/image1.{ext}"));
    package.set_bytes(&part, m.data.clone());
    if package.content_type(&part)?.is_none() {
        super::super::pptx_shapes::add_default_content_type(package, ext, content_type)?;
    }
    Ok(part)
}
