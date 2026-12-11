// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142 T16 T17: the document's groups (`FlowDocument::shape_groups`) are selected, moved, resized and turned as one box, as on the sheet and the slide
//! (`shell::group_box` has the rule: the box, the ratios, the turn about the box's centre). A SmartArt graphic's group (its frame first) is its graphic, not a group of shapes.

use gpui_kit::*;
use ibis_doc_model::{Block, EmuRect, FlowCommand, FlowPos, FlowRunKind, ResizeHandle, ShapeId, ShapeKind};

use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::shell::group_box::{self, GroupBox};
use crate::text_box_panel::BoxDrag;

/// A group of the document whose every shape is selected: its page, its box (EMU of the page) and each shape's place in the text.
pub(crate) struct DocGroup {
    pub page: usize,
    pub group: GroupBox,
    pub at: Vec<(ShapeId, FlowPos)>,
}

impl DocGroup {
    /// The box in points of the page.
    pub fn points(&self) -> (f32, f32, f32, f32) {
        let f = self.group.frame;
        let pt = |v: i64| v as f32 / 12_700.0;
        (pt(f.x), pt(f.y), pt(f.width), pt(f.height))
    }
}

fn emu(v: f32) -> i64 {
    (v * 12_700.0) as i64
}

#[ibis_office_macros::editor_ext(GroupSelection)]
impl BaseEditor {
    /// Where shapes `ids` are in the body's text.
    pub(crate) fn shape_positions(&self, ids: &[ShapeId]) -> Vec<(ShapeId, FlowPos)> {
        let Some(doc) = self.flow() else { return Vec::new() };
        let mut out = Vec::new();
        for block in &doc.body {
            let Block::Paragraph(p) = block else { continue };
            let mut offset = 0;
            for run in &p.runs {
                if let FlowRunKind::Shape(shape) = &run.kind
                    && ids.contains(&shape.id)
                {
                    out.push((shape.id, FlowPos::new(p.id, offset)));
                }
                offset += run.len();
            }
        }
        out
    }

    /// The groups of shapes (not a SmartArt graphic's) of the document.
    fn shape_groups_of_shapes(&self) -> Vec<ibis_doc_model::ShapeGroup> {
        let Some(doc) = self.flow() else { return Vec::new() };
        doc.shape_groups
            .iter()
            .filter(|g| {
                let first = match g.children.first() {
                    Some(ibis_doc_model::GroupMember::Shape(id)) => Some(*id),
                    _ => None,
                };
                let diagram = first.and_then(|id| self.shape_positions(&[id]).first().and_then(|(_, at)| self.shape_at(*at).map(|s| matches!(s.kind, ShapeKind::Placeholder(ibis_doc_model::Placeholder::Diagram)))));
                diagram != Some(true)
            })
            .cloned()
            .collect()
    }

    /// What a press on shape `id` selects: the shapes of its group (as on the sheet and the slide), else nothing more.
    pub(crate) fn group_mates(&self, id: ShapeId) -> Vec<FlowPos> {
        let leaves = group_box::selected_by_click(&self.shape_groups_of_shapes(), id);
        if leaves.len() < 2 {
            return Vec::new();
        }
        self.shape_positions(&leaves).into_iter().map(|(_, at)| at).collect()
    }

    /// The groups whose every shape is selected, with their boxes (all their shapes on one page).
    pub(crate) fn selected_doc_groups(&self) -> Vec<DocGroup> {
        let selected: Vec<(ShapeId, FlowPos)> = self.selected_flow_shapes().into_iter().filter_map(|at| self.shape_at(at).map(|s| (s.id, at))).collect();
        if selected.len() < 2 {
            return Vec::new();
        }
        let ids: Vec<ShapeId> = selected.iter().map(|(id, _)| *id).collect();
        let frame_of = |id: ShapeId| {
            let (_, at) = selected.iter().find(|(s, _)| *s == id)?;
            let (_, (x, y, w, h), _) = self.floating_text_box_frame_of(*at)?;
            Some(EmuRect::new(emu(x), emu(y), emu(w), emu(h)))
        };
        group_box::whole_groups(&self.shape_groups_of_shapes(), &ids, frame_of)
            .into_iter()
            .filter_map(|group| {
                let at: Vec<(ShapeId, FlowPos)> = group.leaves.iter().filter_map(|id| selected.iter().find(|(s, _)| s == id).copied()).collect();
                let pages: Vec<usize> = at.iter().filter_map(|(_, p)| self.floating_text_box_frame_of(*p).map(|(page, _, _)| page)).collect();
                let page = *pages.first()?;
                pages.iter().all(|p| *p == page).then_some(DocGroup { page, group, at })
            })
            .collect()
    }

    /// The selected group whose box holds page point (`x`, `y`) on `page`.
    pub(crate) fn selected_doc_group_at(&self, page: usize, x: f32, y: f32) -> Option<DocGroup> {
        self.selected_doc_groups().into_iter().find(|g| {
            let (gx, gy, gw, gh) = g.points();
            g.page == page && x >= gx && x <= gx + gw && y >= gy && y <= gy + gh
        })
    }

    /// A press on a handle of a selected group's box (`None`: its rotation handle): the group is resized or turned as one.
    pub(crate) fn begin_doc_group_drag(&mut self, page: usize, first: ShapeId, handle: Option<ResizeHandle>, at: (f32, f32), cx: &mut Context<Self>) -> bool {
        let Some(g) = self.selected_doc_groups().into_iter().find(|g| g.group.leaves.contains(&first)) else { return false };
        let leaves: Vec<(ShapeId, EmuRect, i32)> = g
            .at
            .iter()
            .filter_map(|(id, pos)| {
                let (_, (x, y, w, h), _) = self.floating_text_box_frame_of(*pos)?;
                Some((*id, EmuRect::new(emu(x), emu(y), emu(w), emu(h)), self.shape_at(*pos).map_or(0, |s| s.rotation)))
            })
            .collect();
        let Some(&(_, primary)) = g.at.first() else { return false };
        let (gx, gy, gw, gh) = g.points();
        let start = point(px(at.0), px(at.1));
        let drag = match handle {
            Some(handle) => crate::shell::shape_gesture::ShapeDrag::resize_group(leaves.iter().map(|(id, f, _)| (*id, *f)).collect(), handle, g.group.frame, start),
            None => crate::shell::shape_gesture::ShapeDrag::turn_group(leaves, g.group.frame, point(px(gx + gw / 2.0), px(gy + gh / 2.0)), start),
        };
        if let Some(state) = self.doc_state_mut() {
            state.shape_drag = Some(BoxDrag { at: primary, page, frame: (gx, gy, gw, gh), offset: (0, 0), is_inline_picture: false, drag });
        }
        cx.notify();
        true
    }

    /// The box of a group's drag as it is now (points), the box it began with when the pointer has not gone far enough.
    pub(crate) fn doc_group_box_now(&self, drag: &BoxDrag) -> (f32, f32, f32, f32) {
        let to_emu = |d: Pixels| emu(f32::from(d));
        let frames = drag.drag.group_leaves().into_iter().filter_map(|id| drag.drag.group_frame(id, &to_emu, false, false).map(|(f, _)| f));
        group_box::box_of(frames).map_or(drag.frame, |f| (f.x as f32 / 12_700.0, f.y as f32 / 12_700.0, f.width as f32 / 12_700.0, f.height as f32 / 12_700.0))
    }

    /// The end of a group's drag: each shape at the frame and turn the drag gives it (its offset from its anchor moved as much as its frame), one step to undo.
    pub(crate) fn end_doc_group_drag(&mut self, drag: &BoxDrag, cx: &mut Context<Self>) {
        let to_emu = |d: Pixels| emu(f32::from(d));
        let keep = self.text_selection();
        let keep_multi = self.selected_flow_shapes();
        let mut commands = Vec::new();
        for id in drag.drag.group_leaves() {
            let Some((new, turn)) = drag.drag.group_frame(id, &to_emu, false, false) else { continue };
            let Some((_, at)) = self.shape_positions(&[id]).first().copied() else { continue };
            let Some((_, (x, y, w, h), offset)) = self.floating_text_box_frame_of(at) else { continue };
            let old = EmuRect::new(emu(x), emu(y), emu(w), emu(h));
            let size = (new.width != old.width || new.height != old.height).then(|| ibis_doc_model::EmuSize::new(new.width, new.height));
            commands.push(FlowCommand::SetShapeGeometry { at, size, offset: Some((offset.0 + new.x - old.x, offset.1 + new.y - old.y)) });
            if let Some(turn) = turn
                && self.shape_at(at).is_some_and(|s| s.rotation != turn)
            {
                commands.push(FlowCommand::SetShapeRotation { at, rotation: turn });
            }
        }
        if !commands.is_empty()
            && crate::document_values::MOVE_SHAPES.run(self, commands, cx)
            && let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut())
        {
            state.anchor = Some(a);
            state.caret = Some(c);
        }
        self.select_flow_shapes(&keep_multi);
        cx.notify();
    }
}
