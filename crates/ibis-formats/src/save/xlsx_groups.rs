// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where the groups of a sheet are, saved (K0380). The file has one anchor for a group, and its shapes' places are in the group's own space
//! (`chOff`, `chExt`); the model has a place for each shape. A group moved or sized as a whole gets its anchor moved or sized, and a shape
//! moved in it its own `a:xfrm`, with the group's box drawn round its shapes again.

use std::collections::HashMap;

use ibis_doc_model::{EmuRect, GroupMember, ObjectPlacement, Shape, ShapeGroup, ShapeId, Sheet, Slide, sheet_anchor};
use ibis_ooxml::{NodeId, Package, XmlDocument};

use super::super::unsupported;
use super::{ChartSource, XlsxShapeSource, anchor_of, element_of, set_anchor_place};
use crate::Error;

/// A scale and a shift for x and for y: sheet = child * s + t.
#[derive(Clone, Copy)]
struct Space {
    s: [f64; 2],
    t: [f64; 2],
}

// limit-ok: a group's nest is kept within MAX_PARSE_DEPTH by every reader and by `Slide::valid_groups`
fn leaves(group: &ShapeGroup, out: &mut Vec<ShapeId>) {
    for child in &group.children {
        match child {
            GroupMember::Shape(id) => out.push(*id),
            GroupMember::Group(inner) => leaves(inner, out),
        }
    }
}

/// Write where the groups both slides have are now, those whose shapes moved.
pub(super) fn write_group_places(package: &mut Package, shapes: &[XlsxShapeSource], charts: &[ChartSource], sheet: &Sheet, grid_changed: bool, old_slide: &Slide, new_slide: &Slide) -> Result<(), Error> {
    for group in new_slide.groups.iter().filter(|g| old_slide.groups.contains(g)) {
        let mut ids = Vec::new();
        leaves(group, &mut ids);
        let placement = |slide: &Slide, id: &ShapeId| slide.shape_placements.get(id).copied().unwrap_or_default();
        let resync = |id: &ShapeId| grid_changed && new_slide.shape_two_cell.contains(id) && placement(new_slide, id) != ObjectPlacement::MoveAndSize;
        if !ids.iter().any(|id| old_slide.shape_anchors.get(id) != new_slide.shape_anchors.get(id) || placement(old_slide, id) != placement(new_slide, id) || resync(id)) {
            continue;
        }
        let members: Vec<(&Shape, &Shape)> = ids.iter().filter_map(|id| Some((old_slide.shape(*id)?, new_slide.shape(*id)?))).collect();
        let Some(first) = members.first() else { continue };
        write_place(package, shapes, charts, sheet, &members, placement(new_slide, &first.1.id), ids.iter().any(resync))?;
    }
    Ok(())
}

fn write_place(package: &mut Package, shapes: &[XlsxShapeSource], charts: &[ChartSource], sheet: &Sheet, members: &[(&Shape, &Shape)], placement: ObjectPlacement, resync: bool) -> Result<(), Error> {
    let not_yet = || unsupported("シートのグループの移動・サイズの変更");
    let source = |id: ShapeId| shapes.iter().find(|s| s.shape == id);
    let drawing = members.iter().find_map(|(_, m)| source(m.id).map(|s| s.drawing.clone())).ok_or_else(not_yet)?;
    let doc = package.xml_mut(&drawing)?;
    let root = doc.root_element().ok_or_else(|| Error::new("描画の XML が空です"))?;
    let by_id: HashMap<String, NodeId> = doc.descendants(root).into_iter().filter(|&n| doc.local_name(n) == "cNvPr").filter_map(|n| Some((doc.attr(n, "id")?.to_string(), element_of(doc, n)?))).collect();
    let node_of = |id: ShapeId| {
        let native = source(id).map(|s| s.c_nv_pr_id.as_str()).or_else(|| charts.iter().find(|c| c.shape == id).and_then(|c| c.frame_id.as_deref()))?;
        by_id.get(native).copied()
    };
    // The outermost group, and its space, worked out from a shape in it: the shape's own space without that of the groups between.
    let (node, inner) = members.iter().find_map(|(_, m)| Some((node_of(m.id)?, source(m.id)?.source.as_ref()?.group))).ok_or_else(not_yet)?;
    let (anchor, _) = anchor_of(doc, node).ok_or_else(not_yet)?;
    let [sx, sy, tx, ty] = inner.unwrap_or([1.0, 1.0, 0.0, 0.0]);
    let mut space = Space { s: [sx, sy], t: [tx, ty] };
    let mut outer = None;
    let mut turned = false;
    let mut at = doc.parent(node);
    while let Some(n) = at.filter(|&n| n != anchor) {
        if doc.local_name(n) == "grpSp" {
            let xfrm = doc.path(n, &["grpSpPr", "xfrm"]).ok_or_else(not_yet)?;
            let whole = |v: Option<&str>| v.is_some_and(|v| !matches!(v, "0" | "false"));
            turned |= whole(doc.attr(xfrm, "rot"));
            if let Some(inside) = outer.replace((n, xfrm)) {
                space = around(doc, inside.1, space).ok_or_else(not_yet)?;
            }
        }
        at = doc.parent(n);
    }
    let (_, xfrm) = outer.ok_or_else(not_yet)?;
    let rotation = number(doc, xfrm, None, "rot").unwrap_or(0) as i32;
    let flipped = ["flipH", "flipV"].iter().any(|f| matches!(doc.attr(xfrm, f), Some("1" | "true")));
    let (off, ext) = (pair(doc, xfrm, "off", "x", "y"), pair(doc, xfrm, "ext", "cx", "cy"));
    let ch_off = pair(doc, xfrm, "chOff", "x", "y").or(off).ok_or_else(not_yet)?;
    let ch_ext = pair(doc, xfrm, "chExt", "cx", "cy").or(ext).ok_or_else(not_yet)?;
    let to_sheet = |at: [i64; 2], size: [i64; 2]| {
        let v = |i: usize| (at[i] as f64 * space.s[i] + space.t[i]).round() as i64;
        EmuRect::new(v(0), v(1), (size[0] as f64 * space.s[0]).round() as i64, (size[1] as f64 * space.s[1]).round() as i64)
    };
    let was = to_sheet(ch_off, ch_ext);
    // The group moved or sized as a whole: every shape went the way the box round them all did.
    let (a, b) = (union(members.iter().map(|m| m.0)), union(members.iter().map(|m| m.1)));
    let scale = |new: i64, old: i64| if old == 0 { 1.0 } else { new as f64 / old as f64 };
    let k = [scale(b.width, a.width), scale(b.height, a.height)];
    let mapped = |f: EmuRect, sideways: bool| {
        let (kw, kh) = if sideways { (k[1], k[0]) } else { (k[0], k[1]) };
        let (w, h) = (f.width as f64 * kw, f.height as f64 * kh);
        let cx = b.x as f64 + (f.x as f64 + f.width as f64 / 2.0 - a.x as f64) * k[0];
        let cy = b.y as f64 + (f.y as f64 + f.height as f64 / 2.0 - a.y as f64) * k[1];
        EmuRect::new((cx - w / 2.0).round() as i64, (cy - h / 2.0).round() as i64, w.round() as i64, h.round() as i64)
    };
    // (Rounding each corner to an EMU, here and in the command.)
    let near = |a: EmuRect, b: EmuRect| [a.x - b.x, a.y - b.y, a.width - b.width, a.height - b.height].iter().all(|d| d.abs() <= 2);
    let as_one = (!turned || k == [1.0, 1.0]) && members.iter().all(|(o, n)| o.rotation == n.rotation && near(mapped(o.frame, crate::reader::turned_sideways(o.rotation)), n.frame));
    let now = if as_one {
        mapped(was, false)
    } else {
        for (old, new) in members.iter().filter(|(o, n)| o.frame != n.frame) {
            let (Some(node), Some(source)) = (node_of(new.id), source(new.id).and_then(|s| s.source.as_ref())) else {
                return Err(unsupported("グループの中のグラフだけの移動・サイズの変更"));
            };
            super::super::pptx_shapes::write_place_in_group(doc, node, source, old, new)?;
        }
        // The group's box round its shapes again, its space the same. (That of a turned group stays: its middle is what it turns about.)
        if turned || flipped || b.width == 0 || b.height == 0 {
            was
        } else {
            let own = |i: usize, at: i64| ((at as f64 - space.t[i]) / space.s[i]).round() as i64;
            set_pair(doc, xfrm, "chOff", "x", "y", [own(0, b.x), own(1, b.y)]);
            set_pair(doc, xfrm, "chExt", "cx", "cy", [(b.width as f64 / space.s[0]).round() as i64, (b.height as f64 / space.s[1]).round() as i64]);
            b
        }
    };
    set_pair(doc, xfrm, "off", "x", "y", [now.x, now.y]);
    set_pair(doc, xfrm, "ext", "cx", "cy", [now.width, now.height]);
    set_anchor_place(doc, anchor, sheet, sheet_anchor::anchor_from_frame(sheet, now, rotation, placement), now, rotation, resync.then_some(placement));
    Ok(())
}

/// The space round a group: `space` is the group's children's, `xfrm` the group's.
fn around(doc: &XmlDocument, xfrm: NodeId, space: Space) -> Option<Space> {
    let (off, ext) = (pair(doc, xfrm, "off", "x", "y")?, pair(doc, xfrm, "ext", "cx", "cy")?);
    let (ch_off, ch_ext) = (pair(doc, xfrm, "chOff", "x", "y").unwrap_or(off), pair(doc, xfrm, "chExt", "cx", "cy").unwrap_or(ext));
    let mut out = space;
    for i in 0..2 {
        let k = if ch_ext[i] == 0 { 1.0 } else { ext[i] as f64 / ch_ext[i] as f64 };
        if k == 0.0 {
            return None;
        }
        out.s[i] = space.s[i] / k;
        out.t[i] = space.t[i] - (off[i] as f64 - ch_off[i] as f64 * k) * out.s[i];
    }
    Some(out)
}

/// The box round `shapes`, each by the box its anchor would have.
fn union<'a>(shapes: impl Iterator<Item = &'a Shape>) -> EmuRect {
    let mut corners: Option<[i64; 4]> = None;
    for s in shapes {
        let f = sheet_anchor::anchor_box(s.frame, i64::from(s.rotation));
        let [x0, y0, x1, y1] = corners.unwrap_or([f.x, f.y, f.x + f.width, f.y + f.height]);
        corners = Some([x0.min(f.x), y0.min(f.y), x1.max(f.x + f.width), y1.max(f.y + f.height)]);
    }
    let [x0, y0, x1, y1] = corners.unwrap_or_default();
    EmuRect::new(x0, y0, x1 - x0, y1 - y0)
}

fn number(doc: &XmlDocument, node: NodeId, child: Option<&str>, name: &str) -> Option<i64> {
    let node = child.map_or(Some(node), |c| doc.child(node, c))?;
    doc.attr(node, name)?.parse().ok()
}

fn pair(doc: &XmlDocument, xfrm: NodeId, child: &str, x: &str, y: &str) -> Option<[i64; 2]> {
    Some([number(doc, xfrm, Some(child), x)?, number(doc, xfrm, Some(child), y)?])
}

fn set_pair(doc: &mut XmlDocument, xfrm: NodeId, child: &str, x: &str, y: &str, value: [i64; 2]) {
    let node = match doc.child(xfrm, child) {
        Some(n) => n,
        None => {
            // `off`, `ext`, `chOff`, `chExt`, in this order.
            let at = ["off", "ext", "chOff", "chExt"].iter().take_while(|n| **n != child).filter(|n| doc.child(xfrm, n).is_some()).count();
            let prefix = super::prefix_of(doc, xfrm);
            doc.insert_element(xfrm, at, &format!("{prefix}{child}"))
        }
    };
    doc.set_attr(node, x, &value[0].to_string());
    doc.set_attr(node, y, &value[1].to_string());
}
