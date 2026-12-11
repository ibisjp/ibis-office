// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142 T16 T17: a group is selected as one box, as in Office: one frame around its shapes, eight handles and a rotation handle on that frame, the whole box takes the move
//! cursor, and its shapes have no handles of their own. A handle resizes the box and each shape in it by the same ratio (its place and its size, measured from the box's
//! corner); the rotation handle turns every shape about the box's centre. The one rule of the three screens: the sheet and the slide (`Slide::groups`) and the document
//! (`FlowDocument::shape_groups`, its frames in page points turned to EMU) all take the box and the frames from here.

use gpui_kit::{Pixels, Point};
use ibis_doc_model::{EmuRect, ResizeHandle, ShapeGroup, ShapeId, Slide};

use crate::interaction::{self, P};
use crate::shape_gesture::ShapeDrag;

/// A group whose every shape is selected: its shapes and the box around them.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupBox {
    pub leaves: Vec<ShapeId>,
    pub frame: EmuRect,
}

/// The box around `frames` (none for no frame).
pub fn box_of(frames: impl IntoIterator<Item = EmuRect>) -> Option<EmuRect> {
    let mut it = frames.into_iter();
    let first = it.next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x + first.width, first.y + first.height);
    for f in it {
        x0 = x0.min(f.x);
        y0 = y0.min(f.y);
        x1 = x1.max(f.x + f.width);
        y1 = y1.max(f.y + f.height);
    }
    Some(EmuRect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The groups (the outermost ones) of `groups` whose shapes are all in `selected`, with their boxes from `frame_of`.
pub fn whole_groups(groups: &[ShapeGroup], selected: &[ShapeId], frame_of: impl Fn(ShapeId) -> Option<EmuRect>) -> Vec<GroupBox> {
    groups
        .iter()
        .filter_map(|g| {
            let leaves = g.leaf_shape_ids();
            if leaves.len() < 2 || !leaves.iter().all(|id| selected.contains(id)) {
                return None;
            }
            let frame = box_of(leaves.iter().filter_map(|id| frame_of(*id)))?;
            Some(GroupBox { leaves, frame })
        })
        .collect()
}

/// What a click on shape `id` selects: the shapes of the outermost group it is in (a group is selected whole, as in Office), else the shape alone.
pub fn selected_by_click(groups: &[ShapeGroup], id: ShapeId) -> Vec<ShapeId> {
    groups.iter().find(|g| g.contains_shape(id)).map_or_else(|| vec![id], |g| g.leaf_shape_ids())
}

/// The whole groups of a slide's (or a sheet's) selection.
pub fn slide_groups(slide: &Slide, selected: &[ShapeId]) -> Vec<GroupBox> {
    whole_groups(&slide.groups, selected, |id| slide.shape(id).map(|s| s.frame))
}

/// `frame` of a shape in the box `from` when the box becomes `to`: its place and its size by the box's ratios (a box of no width or height keeps the shape's).
pub fn scaled(frame: EmuRect, from: EmuRect, to: EmuRect) -> EmuRect {
    let along = |v: i64, o: i64, ow: i64, n: i64, nw: i64| if ow == 0 { v - o + n } else { n + ((v - o) as f64 * nw as f64 / ow as f64).round() as i64 };
    let length = |v: i64, ow: i64, nw: i64| if ow == 0 { v } else { ((v as f64 * nw as f64 / ow as f64).round() as i64).max(1) };
    EmuRect::new(along(frame.x, from.x, from.width, to.x, to.width), along(frame.y, from.y, from.height, to.y, to.height), length(frame.width, from.width, to.width), length(frame.height, from.height, to.height))
}

/// A shape's frame and turn after its group turns by `delta` (60 000ths of a degree, clockwise) about `center` (EMU): its centre goes round the group's, it turns as much.
pub fn turned_about(frame: EmuRect, rotation: i32, center: (f64, f64), delta: i32) -> (EmuRect, i32) {
    let (s, c) = (delta as f64 / 60_000.0).to_radians().sin_cos();
    let (fx, fy) = (frame.x as f64 + frame.width as f64 / 2.0 - center.0, frame.y as f64 + frame.height as f64 / 2.0 - center.1);
    let (nx, ny) = (center.0 + fx * c - fy * s, center.1 + fx * s + fy * c);
    let frame = EmuRect::new((nx - frame.width as f64 / 2.0).round() as i64, (ny - frame.height as f64 / 2.0).round() as i64, frame.width, frame.height);
    (frame, (rotation + delta).rem_euclid(21_600_000))
}

/// Whether a group's box has the rotation handle: by `shape_items::group_can_turn` (a shape of it turns and none is a chart or the like; a group of lines and connectors only does not).
pub fn turns(slide: &Slide, group: &GroupBox) -> bool {
    crate::shape_items::group_can_turn(group.leaves.iter().filter_map(|id| slide.shape(*id)).map(|s| &s.kind).collect::<Vec<_>>())
}

/// Which handle of the box `frame` is under page point `q` (EMU): a resize handle, the rotation handle (`Some(None)`, where the box `turns`), or none. `scale` is
/// pixels per EMU; the same reach as a shape's handles (`HANDLE_HIT_PX`).
pub fn handle_at(frame: EmuRect, turns: bool, q: P, scale: f64) -> Option<Option<ResizeHandle>> {
    let near = |h: P| ((h.x - q.x).powi(2) + (h.y - q.y).powi(2)).sqrt() * scale <= interaction::HANDLE_HIT_PX as f64;
    if turns && near(interaction::rotation_handle_point(frame, 0, interaction::ROTATE_HANDLE_PX as f64 / scale)) {
        return Some(None);
    }
    ResizeHandle::ALL.into_iter().find(|h| near(interaction::handle_point(frame, 0, *h))).map(Some)
}

/// The drag a press on a handle of the box of `group` begins on `slide` (`None`: the rotation handle). `center` is the box's centre where the pointer's points are.
pub fn gesture(slide: &Slide, group: &GroupBox, handle: Option<ResizeHandle>, center: Point<Pixels>, at: Point<Pixels>) -> ShapeDrag {
    let shapes = group.leaves.iter().filter_map(|id| slide.shape(*id));
    match handle {
        Some(handle) => ShapeDrag::resize_group(shapes.map(|s| (s.id, s.frame)).collect(), handle, group.frame, at),
        None => ShapeDrag::turn_group(shapes.map(|s| (s.id, s.frame, s.rotation)).collect(), group.frame, center, at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_keeps_its_place_in_the_box() {
        let from = EmuRect::new(0, 0, 200, 100);
        let to = EmuRect::new(100, 50, 400, 50);
        assert_eq!(scaled(EmuRect::new(100, 50, 100, 50), from, to), EmuRect::new(300, 75, 200, 25));
        assert_eq!(scaled(from, from, to), to);
    }

    #[test]
    fn a_half_turn_puts_a_shape_on_the_other_side() {
        let (f, r) = turned_about(EmuRect::new(0, 0, 10, 10), 0, (50.0, 5.0), 10_800_000);
        assert_eq!((f, r), (EmuRect::new(90, 0, 10, 10), 10_800_000));
    }
}
