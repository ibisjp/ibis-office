// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0141: which shapes of the document are selected is the shell's `shape_edit.selection` (the one state of the three screens), the shapes named by where they are anchored
//! (`FlowPos::as_shape_id`). The first is the primary: what the handles are drawn on and what the keys, menus and panels act on. This file is the only place of the document
//! screen that writes it; everything else reads it through `shape_is_selected` / `selected_flow_shapes` / `primary_selected_shape` (`all_selected_shapes` for the frames).

use ibis_doc_model::FlowPos;

use crate::ext::*;
use crate::shell::editor::BaseEditor;

#[ibis_office_macros::editor_ext(ShapeSelection)]
impl BaseEditor {
    /// A shape is selected (the white handles; a shape whose text is edited has `box_edit` and none here).
    pub fn shape_is_selected(&self) -> bool {
        !self.shape_edit.selection.is_empty()
    }

    /// The selected shapes, the primary first.
    pub(crate) fn selected_flow_shapes(&self) -> Vec<FlowPos> {
        self.shape_edit.selection.iter().filter_map(|&id| FlowPos::from_shape_id(id)).collect()
    }

    /// The primary of the selection, named when it was selected.
    pub(crate) fn primary_selected_shape(&self) -> Option<FlowPos> {
        self.shape_edit.selection.first().and_then(|&id| FlowPos::from_shape_id(id))
    }

    /// The only write of the selection: `shapes` (the primary first, a place once).
    pub(crate) fn select_flow_shapes(&mut self, shapes: &[FlowPos]) {
        let mut ids: Vec<ibis_doc_model::ShapeId> = Vec::new();
        for s in shapes {
            let id = s.as_shape_id();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.shape_edit.selection = ids;
    }

    /// Nothing is selected.
    pub(crate) fn clear_shape_selection(&mut self) {
        self.shape_edit.selection.clear();
    }

    /// `primary` is the selected shape, and `rest` stay selected with it.
    pub(crate) fn select_shape(&mut self, primary: FlowPos, rest: &[FlowPos]) {
        let mut all = vec![primary];
        all.extend_from_slice(rest);
        self.select_flow_shapes(&all);
    }

    /// The shape the caret stands on selected (a picture or shape just inserted or chosen elsewhere), with the ones selected so far; nothing when the caret is not on one.
    pub(crate) fn select_shape_at_caret(&mut self) {
        let keep = self.selected_flow_shapes();
        let primary = keep.first().copied().or_else(|| self.caret_shape());
        match primary {
            Some(p) => self.select_shape(p, &keep),
            None => self.clear_shape_selection(),
        }
    }

    /// The shape the caret is on or just after (the selected one while the selection is not made yet).
    pub(crate) fn caret_shape(&self) -> Option<FlowPos> {
        self.text_box_at_caret().map(|i| i.at).or_else(|| {
            let (start, _) = self.ordered_selection()?;
            self.floating_text_box_frame_of(start)
                .map(|_| start)
                .or_else(|| (start.offset > 0).then(|| FlowPos::new(start.para, start.offset - 1)).filter(|&prev| self.floating_text_box_frame_of(prev).is_some()))
        })
    }
}
